# Gates: what runs before a push, and what a release needs

- **The acceptance gate** is `make typecheck lint build test vuln deps-check schema-check tidy-check docs-check`.
  `make test` is Docker-free and stack-free: the live Supabase tests are opt-in behind `BRIGADE_TEST_LIVE=1`, which
  `make test-integration-adapter` and `make test-integration-gateway` set (`make test-integration` runs both, and
  so does CI's `supabase` job).
  Run `make supabase-start supabase-env` once, then `make test-all`, before pushing anything that touches
  `supabase/` or `internal/adapters/supabase`.
- **CI's shape** (card 245, owner rulings 2026-11-10). `ci.yml`'s `fast`, `lint`, `windows`, `supabase`, `e2e` and
  `server` jobs run side by side, so a run is as long as its longest job: never make one of them wait on another.
  Every job runs on a runner of GitHub's own, never a Blacksmith one (ADR 0043, the owner's ruling of 2026-12-04:
  they cost nothing on this public repository, and Blacksmith billed with no cap). The goal is each job under five
  minutes. `fast` took about nine there, four of them one test file's, so since work item 556 (ADR 0044, the owner's
  ruling of 2026-12-07) its test step sets `BRIGADE_DOCS_HISTORY_ELSEWHERE` and the tests of
  `scripts/ci/docs_decisions_test.go` skip: `docs-history.yml` runs them each Monday, by hand and on a push that
  changes the check, and `make test` everywhere else, since no other job and no agent sets the variable
  (`scripts/ci/docs_history_test.go` holds the three together). Never set it anywhere else. Splitting `fast` into
  jobs is the owner's word, since a new job of `ci.yml` changes the ruleset below. The `master` ruleset (`master-pr-checks`) requires `fast`, `lint`, `supabase`, `e2e`
  and `server` by job name: a job added or renamed in `ci.yml` changes the ruleset in the same piece of work, or it gates
  nothing (or blocks every pull request). There is no macOS job and no cross-host `reproducibility` job; never
  add one back without the owner. The `fast` job passes `go_test_p=4` to `make test`; everywhere else the pin is 2.
  It also passes `go_test_timeout=10m` (5m until ADR 0043 moved it to GitHub's slower runner), where the Makefile's
  pin is 15m (work item 400). A hung test must be ended
  by `go test`, which names it and prints its goroutines, and never by the job, which names nothing: the
  `timeout-minutes` of a job that runs `go test` stays above the start of its test step, plus the start of the
  last package in it, plus the `-timeout`, plus the minute `go test` waits before it kills a test binary, with
  room for a cold build cache. `ci.yml`'s header has the rule and a comment beside each such limit has the sum:
  change a timeout, a limit or what runs before the tests, and do the sum again.
- **The server** (work item 89, `.context/plans/brigade-server.md`). `server/` is a Rust workspace that shares no
  code with the Go side and is outside the acceptance gate: never make `make test`, `make push` or a Go package
  depend on it. Its gate is `make server-check server-test server-deps-check`; run it before pushing anything
  under `server/`. CI runs master's plugin on the last released server and on the oldest that is promised to work,
  and the last released plugin on master's server, after it (work item 741, `scripts/ci/versions-apart.sh`): what a red
  one shows is mended in the code, because the two are never updated on one day; `needsServer` in `internal/harness/e2e`
  is for a test of what the older server lacks, and for nothing else. The oldest server, `oldest_server` in the Makefile,
  is a floor that moves on the owner's word alone (ADR 0112). **The board's rules are written twice** (work items 582 and 588, ADRs 0055 and 0066): a change to what
  `internal/harness/workitem` reads or writes, to what `brigade work-item` or `brigade roadmap` writes or refuses, to `protocol.Sanitize` or to `doing.CarriesCredential`, and a Go
  toolchain with another version of Unicode, takes `make board-cases`, the same change in
  `server/crates/brigade-board` and the server's gate, in one commit. Never edit an answer in
  `internal/harness/workitem/testdata/boards` or in `acts.json` beside it by hand. Every crate it links is named in `server/deny.toml`, and a new one is added there in the same
  change. **The board's app** (`server/app`, work items 591 and 587, ADR 0063) is committed built, because the server has
  it in its binary: after any change under `server/app/src`, or a merge that touches it, run `make server-app`, commit
  `server/app/built` with it, and never merge or edit a file there by hand. Its checks are `make server-app-check
  server-app-test server-app-e2e`, in all three browsers on a developer's machine; CI has Chromium alone, the first two in
  `lint` and the last in `server`, so a red `lint` can be the app's. Cavalry is a git dependency pinned to one commit in `server/crates/brigade-log/Cargo.toml`: a new pin
  has to open in place the directory the pin before it wrote, because no command starts a log again from a
  snapshot (ADR 0016), and `Shape` in `feed.rs` is the one place a pin's differences
  go. `crates/brigade-server/tests/stored.rs` starts each build on the feed the last release left (work item
  387), and `server/testdata/stored/README.md` says how a release's directory is written: a pin that cannot
  open it fails the `server` job and is not moved to. CI's `server` job runs the gate and is required by the `master` ruleset since the first server release
  (the plan's ruling 5). The server and its app are released with the plugin, under one number and one tag (ADR 0110): `make release` writes `server/VERSION`,
  the workspace's version and the lock file, and nobody else does. The server's own tags, `server-v*`, ended at 0.19.0. The contract
  (`docs/backend-rest-v1.md`) is frozen at version 1 since that release and still changes only in one commit
  with the adapter, the stand-in and a green conformance run.
- **A release is one: plugin, server and app** (the owner's word of 2026-12-29, decision `4583b62a` on the project Brigade, work item
  740, ADR 0110). One version, one tag `v<version>` on one commit, one release page, one list of changes. `release.yml` builds all of it
  and publishes only when all of it is there: never split it into two workflows, and never publish in a job before its last. Between the
  release commit's green CI and the tag, `make release` has `release-build.yml` build the same from that commit and publish nothing,
  because a tag cannot be taken back and nothing earlier builds the server on macOS or ARM; nothing overrides a red build.
- **A release stands on a green run** (work item 399, ADR 0015; the owner's ruling of 2026-11-22). `make release`
  reads `ci.yml`'s run with `scripts/release-ci-check.sh` and prints what it is: on the commit it starts from,
  before anything is changed, and on the release commit, between its push and the tag. A run in progress is waited for, in every case. Over a
  red run, or none, they stop. `release_over_ci=<the red run's id>` on the command line, or
  `release_over_ci=missing:<the commit's sha>`, releases anyway: that variable is the owner's to allow, and a
  session passes it only on his word, given for that run or that commit. Never tag a release by hand past the check: run
  `scripts/release-ci-check.sh "$(git rev-parse HEAD)"` first. After a stop with the release commit already
  pushed, the same `make release` again goes on from the check, once the run is green or with the override.
  `release.yml` asks again before it builds or publishes (work item 416, ADR 0028):
  `scripts/ci/release-guard.sh` holds that the tag's commit is on `master` and that `ci.yml` is green on it. The
  override reaches it in the tag's message, where the script writes the `release_over_ci` it was
  given as a line of its own, and nowhere else: never write that line by hand. A tag pushed by hand over a red or
  a missing run, or on a commit `master` does not hold, publishes nothing, and its tag stays, because the
  ruleset `protect-release-tags` lets a release tag be neither changed nor deleted: the release then takes the
  next version. Change the guard only just after a release, never just before one: a fault in it stops the next
  tag's workflow, with the tag public.
- **Release pins.** Never commit a `plugin/bin/checksums.txt` or `plugin/bin/VERSION` you did not produce with
  `make release`; `muse/brigade/bin/` carries copies the release sequence writes. `make checksums-check` requires
  the committed file to be reproduced by a fresh cross-compile or backed by the published release (in the
  pre-release `0.0.0` state it requires the file to be empty and skips the rest). The commit that
  `.claude-plugin/marketplace.json`, `.agents/plugins/marketplace.json` and `.grok-plugin/marketplace.json` name
  is a release pin too (work items 424 and 543, ADRs 0030 and 0048): Claude Code, Codex CLI and Grok Build give
  their members the package at that commit, so it is always the commit of a published release, the same in the
  three files, and only `scripts/release-pin.sh` writes it, as the last step of `make release` or by itself as
  `make release-pin version=<v> work_item=<n>` after a release that stopped before it. Never edit it, and never
  put a file back to the package's directory: every push would then reach those members again. A change under
  `plugin/`, `codex/brigade/` or `grok/brigade/` reaches them with the next release.
- **The Muse marketplace catalog** (cards 115, 114). `marketplace.json` at the repository root is what Muse reads
  first in a checkout; its one entry carries the package digest Muse computes over `muse/brigade/`, and Muse refuses
  an install whose tree does not match it. `internal/musedigest` computes the same value without Muse (SHA-256
  over each file's path, a zero byte, its bytes and 0xFF, in byte order of the paths; its tests pin the digests
  Muse reported). `make muse-digest` (`go run ./cmd/brigade-muse-digest write`) rewrites the catalog after any
  change under `muse/brigade/`, `make release` rewrites it in step 4, and `make muse-plugin-check`, `make test`
  and `release.yml`'s guard verify it on every machine, so **no machine needs Muse Code**, the release machine
  included (the owner ruling of 2026-10-17 put Muse there "for now"; card 114's done criterion ended that). Where `muse` is on PATH, `make test` also has Muse
  install the package from the catalog in a throwaway root: the cross-check that the reproduction still is what
  Muse computes. Every file under `muse/brigade/` counts, an ignored `.DS_Store` included, so
  `make muse-plugin-check` and `release-prep.sh` refuse a file there that git does not track. Never hand-edit the
  digest.
- **Package checks.** `make plugin-check` carries the Claude Code plugin tree's checks: the `plugin/` file
  allowlist, mode 100755 in git for `plugin/bin/brigade`, `VERSION == plugin.json`, no `.mcp.json`, `mcpServers`
  or `channels`, exec-form hooks whose command paths exist and are executable, `sh -n` and `shellcheck -s sh`, and
  the only secret scan (`scripts/ci/no-secrets.sh`), and the pin below. `plugin/bin/brigade.exe` is the committed Windows launcher
  (card 133, `cmd/brigade-launcher`): never hand-built, never version-stamped; `make launcher-check` (CI's `fast`
  job) rebuilds it with the release flags and diffs, so a change to its source, a toolchain bump or a bump of
  `golang.org/x/sys` (the one module it links; the monthly dependency agent does that one itself) means
  `make launcher` and committing the result in the same commit. `make muse-plugin-check` is the same for `muse/brigade/`:
  allowlist, native manifest, one wrapper per hook, assets equal to `plugin/bin`'s; `make codex-plugin-check` for
  `codex/brigade/`: allowlist, native manifest, the three exact hook commands, `.agents/plugins/marketplace.json`,
  assets equal; `make grok-plugin-check` for `grok/brigade/`: allowlist, native manifest, the four exact hook
  commands, `.grok-plugin/marketplace.json`, assets equal. Those two and `make plugin-check` also hold the pin
  (`pin.go`): the three marketplace files in the pinned form, one commit in all three, and, read from git where
  the clone has the tag of the release `plugin/bin/VERSION` pins, that commit a release tag's and holding the
  three packages; a release that is tagged while the pin is still
  at the one before prints `behind:` and passes, because that is the state between a release and its last step.
  `release.yml` runs Grok Build's check at every tag, so change the pin's rules, like the guard, only just
  after a release. `make antigravity-plugin-check` for `antigravity/brigade/` (work item 532, ADR 0039): allowlist,
  native manifest, the three exact hook commands, assets equal; it holds no pin, because a member installs the
  package from a release's tag. Each of the five also fails on a skill whose
  `description` is over 1,024 characters, the length a host may refuse (work item 306; the limit and its sources
  are beside `DescriptionLimit` in `internal/packagecheck/description.go`). The five targets are names over one check
  (work item 382): `internal/packagecheck`, run by `go run ./cmd/brigade-packages check <harness id>`, with what the
  packages share written once and each package's own rules in a file of its own. A new harness package gets an entry
  in `docs/harnesses.json`, its rules there (a test fails while the registry lists a harness the check has no rules
  for), a `make` target and a job step in `ci.yml`.
- **shellcheck is pinned.** CI's Ubuntu runner (GitHub's `ubuntu-24.04` image since ADR 0043; Blacksmith's from P5-17
  until then) has shellcheck **0.9.0**, printed by `ci.yml`'s `fast` job in its "Runner image inventory" step (run
  47369702877); this machine has 0.11, and versions disagree (0.10 reported SC2317 for a trap-invoked function's
  body and SC2015 for `A && B || C`; 0.11 reports SC2329 for the same function). Before pushing a shell file run
  `docker run --rm -v "$PWD:/mnt" -w /mnt koalaman/shellcheck:v0.9.0 -s sh <file>` as well as the local one, and
  re-pin this sentence and `scripts/ci/README.md`'s copy whenever the inventory step prints a different version.
- **The documentation gate** (`make docs-check`, card 110) runs inside `make test`, in CI's `fast` job, as a
  precondition of `scripts/release-prep.sh` and as a guard step of `release.yml`. The rules are in
  [documentation.md](documentation.md). A release with no `## [<version>]` changelog section does not leave
  the developer's machine.
- **Local development.** `make plugin-dev` writes the dev-binary pointer and starts Claude Code with the local
  plugin; `make plugin-dev-off` removes it. Two personas on one machine: pass
  `--settings '{"pluginConfigs":{"brigade@inline":{"options":{"config_dir":"<dir>"}}}}'` (P7-7: each persona is
  its own credential store).
- **Scripts that run outside the current session** (proof and experiment scripts; the e2e, proof,
  harness-smoke and plugin-dev targets) strip the inherited session environment **by prefix**, never by a name
  list: unset every variable whose name begins with `CLAUDE` (no underscore, so `CLAUDECODE` as well as
  `CLAUDE_*`) plus `AI_AGENT`, keeping only `CLAUDE_CONFIG_DIR`; a Muse session strips `MUSE_*` the same way. The
  enumerated eight-name list in plan 9.6/7.4 is short by at least three (`CLAUDE_CODE_BRIDGE_SESSION_ID`,
  `CLAUDE_EFFORT`, `AI_AGENT`, measured in E0-4 and E0-7), and the next release of a harness can add more.
- **Evidence.** Experiment reports live in `docs/experiments/` (indexed in its README) and their driver scripts in
  `scripts/experiments/`; research digests and their evidence under `docs/research/` (the threat model defines
  U-01..U-25, I-01..I-33, E2E-*, CI-*; U-26..U-28 and I-34 are the folder-sync plan's additions, its sections
  9.8/9.9). Scratch in `.ignored/`; plans in `.context/plans/`.
