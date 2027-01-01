# Know the CI

| Workflow | When | Jobs |
| --- | --- | --- |
| `ci.yml` | every push and pull request | `fast` (Ubuntu: the gate without lint and without `scripts/ci/docs_decisions_test.go`, `checksums-check`, `plugin-check`, `launcher-check`, `muse-plugin-check`, `codex-plugin-check`, `grok-plugin-check`, `antigravity-plugin-check`, `docs-check`, `functions-check`), `lint` (`make lint`), `windows` (the suite minus the files tagged `!windows`), `supabase` (pgTAP, the advisor lints and the adapter's live tests against a local stack), `e2e` (conformance(supabase) and `make e2e` against a local stack of its own), `server` (the Rust workspace under `server/`: `make server-check`, `make server-deps-check` and `make server-test`, then this commit and the last release on each other's side ([a server and a plugin of different versions](tests.md#a-server-and-a-plugin-of-different-versions))), `deploy-staging` (master, when `BRIGADE_STAGING` is set: a hosted Supabase project, never the development server) |
| `deploy-development.yml` | when `ci.yml` ends green on a push to `master`, and on dispatch | `pick`, `build`, `deploy`: the newest green commit goes to [the development server](development-server.md) |
| `docs-history.yml` | each Monday, on dispatch, and on a push to `master` that changes `internal/docscheck` or its tests | `history`: the tests of `scripts/ci/docs_decisions_test.go`, the docs gate's history half, which `fast` skips (ADR 0044) |
| `app-browsers.yml` | by hand alone, on a pushed branch: `gh workflow run app-browsers.yml --ref <branch>` | `chromium`, `firefox`, `webkit`: the tests of the board's app in that browser. Required by nothing. `webkit` is Playwright's for Linux, and what Safari on a Mac does of its own it does not show |
| `go-under-load.yml` | by hand alone: `gh workflow run go-under-load.yml --ref <branch>` | `longer`, `shipped`: the Go tests three times on a busy machine, with the longer limits that `make test` gives them and with the ones that ship (ADR 0149). The summary names each red test and the seed of its order. Required by nothing. The end-to-end tests against the built server are not in it |
| `release.yml` | a `v*` tag | `guard` (the tag's commit is on `master` with green CI, and the tree names the tag's version everywhere), `build` (`release-build.yml`), `publish` (the page with every file, the image, the notes), which starts only when all of the build is there |
| `release-build.yml` | called by `release.yml`; on dispatch, by `make release` before its tag | builds the plugin's six binaries, the server's three and the server's image for two architectures from one commit, checks them, and publishes nothing |
| `send-release-notes.yml` | weekly, and on dispatch | the release-notes email ([Send the release notes](../release/release-notes.md)) |
| `keepalive.yml` | daily | one job per hosted project ([Arm the keep-alive](../../project-owner/install/keep-alive.md)) |
| `update-documentation.yml`, `update-dependencies.yml` | monthly, and on dispatch | the scheduled jobs: one run writes, gates, reviews and opens the pull request ([Use the repository's agents](../contribute/repository-agents.md)) |
| `review-repository.yml` | no longer: no schedule, and turned off in GitHub's settings | the repository review, in the scheduled jobs' form ([ADR 0152](../../decisions/0152-stop-the-monthly-repository-review-and-keep-its-workflow.md)) |
| `review-pull-request.yml`, `claude.yml`, `auto-merge.yml` | a pull request; a review or an `@claude` on one | the reviewer, the fixer and the merge of a pull request labelled `auto-merge` ([Use the repository's agents](../contribute/repository-agents.md)) |

[scripts/ci/README.md](../../../scripts/ci/README.md) is the reference: every workflow, every script under
`scripts/ci/` and `scripts/`, what calls it, how to run it locally, the required GitHub configuration (secrets,
variables, rulesets) and the fixtures. The runner is GitHub's own `ubuntu-24.04` image (ADR 0043), whose
tool versions the `fast` job prints in its "Runner image inventory" step; shellcheck is 0.9.0 there. Every CI job
sets `timeout-minutes`.

A Go test that hangs is ended by `go test`, not by the job. `make test` gives each package `go_test_timeout`,
15m on your machine; the `fast` job passes `go_test_timeout=10m`, under its own limit of 25 minutes. `make
server-test` has `go_server_timeout` for the same, 15m on your machine and 5m in the `server` job. The job then
fails, and its log has `panic: test timed out after 10m0s`, the test still running under `running tests:`, and
every goroutine. A job that ends as cancelled at its limit names nothing, so the limit of each job that runs
`go test` (`fast`, `windows`, `supabase`, `server`, and `docs-history.yml`'s `history`) stays above its test timeout by the sum the comment beside
it in its workflow gives. To end a hang sooner on your machine, pass a timeout above your slowest package:
`make test go_test_timeout=3m`.

The first six jobs of `ci.yml` wait on nothing, so a run is as long as its longest job (card 245: under five
minutes, from eleven). `fast` leaves the docs gate's history tests to `docs-history.yml` by setting
`BRIGADE_DOCS_HISTORY_ELSEWHERE` (ADR 0044): `make test` on your machine still runs them, and so does every
`make push`. The `master` ruleset requires `fast`, `lint`, `supabase`, `e2e` and `server` by job name: add or
rename a job and the ruleset together; `docs-history.yml`'s is not required. `windows` is not required; `server` is, since the first server
release (work item 89). No job runs on macOS: a person's commit has passed `make push` on the
developer's machine, a Mac today, before it reaches origin, and a release is where the Linux rebuild must
reproduce the checksums `make release` pinned.

A run of `ci.yml` on `master` is never cancelled: each has a concurrency group of its own, so every push keeps
its run to the end, and `make release` finds a result for the commit it starts from (work
item 449; before it, a newer push cancelled the run before it, and a cancelled run is red). On a pull request's
branch a newer push still cancels the older run. `scripts/ci/ci_concurrency_test.go` holds both.
