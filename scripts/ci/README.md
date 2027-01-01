# CI, proof and release scripts

Every script under `scripts/` and `scripts/ci/`, what invokes it, and what it needs to run. The shape is the
house's `thinktech-php/.github/scripts/README.md`: a workflow table, one section per script naming its caller
and its runtime dependencies, and a `| Type | Name | Notes |` table of the GitHub configuration the workflows read.

Two adaptations of that shape, both deliberate:

- **It lives beside the scripts themselves, rather than under `.github/`.** Brigade's CI scripts are not
  workflow-only: of the thirty-one shell scripts, fifteen are named by a `make` recipe, ten are reached from
  a workflow, or from a script a workflow runs, without a target of their own, one (`release-ci-check.sh`) is
  run only by other scripts, on both sides, and the remaining five are run by nothing: two by hand and three
  retired, of which the tests still run one subcommand each. Moving them would break the package check's
  shellcheck of `scripts/ci/*.sh` and `scripts/*.sh`, the `make` recipes that name them by path, the workflows'
  steps, and the Go drift tests that open them by path.
- **It also carries the workflow table** that the house keeps in `thinktech-app/.github/workflows/README.md`,
  rather than a second index over there. Ten of Brigade's fourteen workflows name a script of these two
  directories, and two indexes of the same thing drift. `thinktech-php` keeps its own workflow table out of its
  own workflow directory for the same reason.

Callers are named by `make` target and by workflow job or step, never by line number: the Makefile and the
workflows renumber on every edit, and a `grep` for a target name or a step name is what actually proves the claim.

## Workflows

| Workflow | Trigger | Purpose |
| --- | --- | --- |
| `.github/workflows/ci.yml` | push to `master`, and every pull request | Seven jobs, the first six side by side (card 245): `fast` (typecheck, unit + conformance(fs) + conformance(rest) tests, vuln, dependency and schema guards, `make checksums-check`, `make plugin-check` and the other package checks, `make docs-check`, `make functions-check`), `lint` (`make lint`, and the board's app of `server/app`: its types, its built files compared, its tests in Chromium, `make server-app-check server-app-test`), `windows` (build, vet and the suite minus the files tagged `!windows`), `supabase` (a local stack: pgTAP, advisor lints, the adapter's live tests, `make test-integration-adapter`, and the webhook gateway for a team on the stack, `make test-integration-gateway`), `e2e` (a local stack of its own: conformance(supabase), `make test-integration-conformance`, and `make e2e`), `server` (work item 89: the Rust workspace under `server/`, with Go set up beside Rust because its oracle is the conformance suite through `bin/brigade`'s `rest` adapter: `make server-check`, `make server-deps-check` with cargo-deny, `make server-test`, this commit and the last release on each other's side, `make versions-apart-plugin versions-apart-oldest versions-apart-server`, and the app on the built server in Chromium, `make server-app-e2e`), and `deploy-staging` (skipped until `BRIGADE_STAGING` is set). No job runs on macOS. |
| `.github/workflows/docs-history.yml` | weekly cron (`41 6 * * 1` UTC), `workflow_dispatch`, and a push to `master` that changes `internal/docscheck/`, `internal/adapterkit/`, `internal/testutil/`, `go.mod`, `go.sum`, `scripts/ci/docs_decisions_test.go`, the helpers of `docs_check_test.go` and `checks_test.go` it calls, or the workflow | One job, `history`: `go test -race` of the five tests of `docs_decisions_test.go`, the docs gate's history half, which `ci.yml`'s `fast` job skips by setting `BRIGADE_DOCS_HISTORY_ELSEWHERE` (work item 556, ADR 0044). Runs no script of these two directories and is no required check. `docs_history_test.go` holds its `-run` pattern to the file's tests. |
| `.github/workflows/app-browsers.yml` | `workflow_dispatch` alone, on the branch it is started for | `make server-app-test` once in each of the three browsers, a job for each, side by side (work item 827). `contents: read`, no secret, no agent, no required check: `ci.yml`'s `lint` holds Chromium on every push |
| `.github/workflows/go-under-load.yml` | `workflow_dispatch` alone, on the branch it is started for | `go test -p 16` of `cmd/` and `internal/` on four cores beside four loops, three rounds, once with the longer limits of the tests' build and once with the shipped ones (work item 827, ADR 0149). A red with the longer ones ends the job red; with the shipped ones it is counted. `contents: read`, no secret, no agent, no required check |
| `.github/workflows/release.yml` | a pushed `v*` tag | The release of the plugin, the server and its app (work item 740, ADR 0110). `guard`: the tag is not published already, `release-guard.sh` (its commit is on `master`, `ci.yml` is green on it, work item 416) and `release-version.sh` (the tree names the tag's version everywhere). `build`: `release-build.yml`. `publish`, only when all of the build is there: `release-files.sh`, a draft with every file, the image under its version, the page, the image's `latest`, and `release-notes.yml` dispatched — a `workflow_dispatch` run, the one event `claude-code-action` accepts from a tag push (measured on v0.5.0, run 34537045037). `publish` alone holds a token that writes. |
| `.github/workflows/release-build.yml` | called by `release.yml`; `workflow_dispatch` with a commit, from `scripts/release-build-check.sh` before `make release` tags | Builds what a release carries and publishes nothing: `plugin` (the package checks, `make cross` against `plugin/bin/checksums.txt`, goreleaser's own build against it with `release-verify.sh`), `linux` (the server for two architectures), `macos` (the server for arm64) and `image` (the server's image for two architectures, kept as files). A token that reads, and no secret. |
| `.github/workflows/keepalive.yml` | daily cron (`37 10 * * *` UTC) and `workflow_dispatch` | Runs `keepalive.sh` **once per hosted project** — one job per project, each with its own variable pair — so every Free-plan project answers a few database requests a day and none is ever paused. Jobs: `keepalive-aafp-board-review-team` (the AAFP Board Review team's project). |
| `.github/workflows/claude.yml` | `pull_request` (labeled, and only the `claude` label's own event), `pull_request_review`, comment events on a pull request, `workflow_dispatch` | The agent a pull request can call: applies a reviewer's blockers on a PR branch, or does what a person's `@claude` on the pull request asks. An issue starts nothing here, by its label or by a comment on it (work item 433 removed the issue-driven loop, ADR 0032). Bounded by a derived fix cap (`MAX_ATTEMPTS 3`), actor filters and per-PR concurrency. It tells the reviewer agent's reviews and comments from everyone else's by the whole login `claude[bot]`, never by a prefix (work item 397). Every run of one pull request waits its turn in the concurrency group (`queue: max`, work item 398): without it a newer waiting run takes the place of an older one. The agent's commands run in the foreground, fifteen minutes by default and never in the background, so `make test` ends before the session does. Two jobs: `agent`, then `approve-fixer-runs` (`needs:`), the one that holds `GH_ACTIONS_TOKEN`. The agent's `gh` holds a token of the Claude GitHub App, on this repository alone, asked for at `contents: read` and `actions: read` over the action's own wish, with pull requests and issues left at write for its comments (work item 450, ADRs 0049 and 0050), so its comments are `claude[bot]`'s and its `gh` cannot write contents. Its `git push` goes with the job's own token, as `github-actions[bot]`, which is why the job grants `contents: write`; the runs the push raises are held at `action_required` until `approve-fixer-runs` approves them (work item 438, ADR 0033). After the agent step, "Name the tools the agent was denied" prints the names of the tools the session was refused, and never an input. |
| `.github/workflows/review-pull-request.yml` | `pull_request` (opened/synchronize/reopened), same-repo only, and never a branch that begins `scheduled/` (a scheduled job's pull request was reviewed in the run that opened it) | Deterministic guard (release pins, the `go` line, the protocol join) then the read-only reviewer agent; fails loudly if no review of `claude[bot]` lands at head, and comments on the PR when the guard trips. The agent's `gh` holds a token of the Claude GitHub App, because its review has to be `claude[bot]`'s, and its step asks for that token at `contents: read` and `issues: read` (`additional_permissions`): it can review and comment and cannot merge. That boundary is Anthropic's exchange honouring the wish, measured once, and not GitHub's `permissions:`. Its git presents the job's own token, which is `contents: read`: that one is GitHub's (work item 438, ADR 0033). |
| `.github/workflows/auto-merge.yml` | `pull_request_review` (submitted) | Merges an `auto-merge`-labelled PR with `GH_ACTIONS_TOKEN` when the reviewer agent approved its current head, at that commit only: it runs the default branch's `auto-merge.sh`, which waits for the base branch's required checks on the approved commit and merges with `--match-head-commit`, never `--auto` (work item 574, ADR 0052; the token bypasses the ruleset, so that wait is the gate). The label is compared by its whole name. The approval counts only from the login `claude[bot]`, compared whole: a prefix test would take the approval of any account whose login begins with `claude` (work item 397; `loop_login_test.go`). The `master` ruleset makes five CI checks required (`fast`, `lint`, `supabase`, `e2e` and `server`), which the script reads from the ruleset. |
| `.github/workflows/update-documentation.yml` | monthly cron (`17 9 1 * *` UTC), `workflow_dispatch` | A scheduled job (work item 433, ADR 0032): the structural documentation refresh, written, gated, reviewed and landed in one run by `scheduled-job.sh`. Three jobs: `sweep` (no agent: removes the branch of an earlier run whose pull request is merged or closed, and stops the run while one is open), `work` (`contents: read`: the writer by `documenter.md`, the gate `make docs-check test`, a reviewer, one fix cycle, a second review, the decision, a look for a token in what leaves, the commits as a bundle) and `land` (no agent: pushes `scheduled/update-documentation-<date>` and opens the pull request `434: …` with `GH_ACTIONS_TOKEN`). Its pull request merges when the required checks are green. From a marked line on, its text is the same as the two below. |
| `.github/workflows/review-repository.yml` | `workflow_dispatch` only, at the owner's word, and turned off in GitHub's settings | It no longer runs (the owner's word of 2027-01-01, work item 878, ADR 0152); until then a monthly job. The scheduled jobs' form, the same three jobs: the reviewer agent in its writing mode reads what changed since its last pass and commits minimal fixes; the gate is `make typecheck tidy-check lint build test deps-check schema-check plugin-check`; its pull request `436: …` is never merged by the run and waits for the owner. |
| `.github/workflows/release-notes.yml` | `workflow_dispatch` only — from `release.yml` after the publish, or by hand with `-f tag=v…` (the `release: published` and `workflow_call` triggers are gone: the job token raises no `release` event, and a call from the tag-push workflow ran the action under `push`, which it refuses, run 34537045037) | Drafts the published release's notes from `CHANGELOG.md` and the log with one agent, in an order said once for its four prompts (the changelog's "who must act" lines right after the first line), refuses anything that does not exist and notes without those lines with `release-notes-lint.sh`, has a second agent review the draft against the sources, allows one fix cycle whose review is bounded to the first review's findings and the lines the fix changed, and only then publishes the notes and opens the "run `/brigade:update`" announcement — both from shell steps, idempotently. The announcement step, `announce-release.sh`, also closes the announcements of the releases before it. Two jobs (work item 438, ADR 0033): `notes` runs the agents, the lint and the gate under `contents: read`, each agent handed the job's own token; `publish` runs no agent, starts only when `notes` ended green, takes its artifact and makes the two writes. With `-f dry_run=true` a run goes through both and publishes and announces nothing. |
| `.github/workflows/send-release-notes.yml` | weekly cron (`23 14 * * 1` UTC) and `workflow_dispatch` (`audience` = `preview` or `recipients`, `from` = the first tag to cover, `draft_run` = an earlier run whose approved draft is sent as it is) | Emails a list of recipients what changed in the releases published since the last email (card 43). `send-release-notes.sh` decides which releases and reads the list; one agent drafts from the changelog and the published notes, `release-notes-lint.sh` in its `email` kind and a second agent gate the draft with one fix cycle, the second review bounded to the first review's findings and the lines the fix changed, and a mail step sends it with every reader as `bcc`. A run by hand is a preview unless it says `audience=recipients`. With `draft_run` no agent runs: what was previewed is what is sent. Without the mail configuration the scheduled run is a green no-op. The job is read-only and each agent is handed its token (work item 438, ADR 0033). |
| `.github/workflows/update-dependencies.yml` | monthly cron (`29 11 1 * *` UTC), `workflow_dispatch` | A scheduled job, the same three jobs: `go.mod`, `tools.mod` and, when `golang.org/x/sys` moves, the rebuilt Windows launcher by the writer (`developer.md`, dependency-update mode), with the update's own entry in `CHANGELOG.md` under `## [Unreleased]` (work item 439); the action pins reported, not edited, in the writer's report, which is the pull request's body; the owner moves them on master directly. The gate is `make typecheck tidy-check lint build test deps-check plugin-check launcher-check`; its pull request `435: …` merges when the required checks are green. |
| `.github/workflows/deploy-development.yml` | `workflow_run` of `ci.yml` (completed, on `master`) and `workflow_dispatch` | The development server follows `master` (work item 737, ADR 0111). Three jobs, all through `deploy-development.sh`: `pick` (the newest commit of `master` whose run of `ci.yml` for a push is green, and nothing when the registry has it), `build` (the server for linux/amd64 on Debian 12, which calls itself `<version>-dev+<commit>`; no write permission, because it runs the code of every crate) and `deploy` (`packages: write`: the tag `development` of `ghcr.io/appshapes/brigade-server`, then the server's page `/build` until it names the build). The server's machine takes the build from the registry by itself; the workflow has no key, no role and no `id-token`. Red for a build that does not compile or that the server went back from; a registry or a server that does not answer is a warning. |
| `.github/workflows/experiment-windows-hooks.yml` | `workflow_dispatch` only | The experiment the native Windows plan rested on (card 133), kept as its record and never run on a push: one job, `probe`, on a Windows runner, which copies `plugin/` as it ships, puts the probe program of `scripts/experiments/windows-hook-probe` beside the bootstrap as `bin/brigade.exe`, runs one headless Claude Code session and reads the probe's log. It runs no script of these two directories. Report: [E11](../../docs/experiments/E11-windows-hook-resolution.md). |

## Index

| Script | Invoked by |
| --- | --- |
| `scripts/proof.sh` | `make e2e` → `ci.yml`'s `e2e` job |
| `scripts/proof-live.sh` | `make proof`, after `make e2e` |
| `scripts/proof-headless.sh` | nothing since work item 415 (retired); its `judge` subcommand by `make test` |
| `scripts/proof-idle-wake.sh` | nothing since work item 415 (retired); its `wake` subcommand by `make test` |
| `scripts/proof-crash-resume.sh` | nothing since work item 415 (retired); its `catchup` subcommand by `make test` |
| `scripts/harness-smoke.sh` | `make harness-smoke` |
| `scripts/release-prep.sh` | `make release` |
| `scripts/release-pin.sh` | `scripts/release-prep.sh`, as its last step after the tag, and `make release-pin`, by itself after a release that stopped before it (work items 424 and 543, ADRs 0030 and 0048) |
| `scripts/release-stored.sh` | by hand, by the session that cut a release, once the packages point at it (work item 746) — no `make` target: it needs `cargo`, has the released server write the directory that every later build is held to, and pushes it |
| `scripts/release-board-notes.sh` | by hand, by the session that cut a release, once the board has it as out (work item 745, ADR 0116) — no `make` target: it waits for `release-notes.yml` and puts the page's text on the board |
| `scripts/release-ci-check.sh` | `scripts/release-prep.sh` (twice: the commit it starts from, and the release commit before the tag); `scripts/ci/release-guard.sh` in `release.yml`; by hand before a tag pushed by hand |
| `scripts/release-build-check.sh` | `scripts/release-prep.sh`, between the release commit's green CI and the tag (work item 740): starts `release-build.yml` on that commit and waits for it |
| `scripts/release-sides.sh` | `scripts/release-prep.sh`, before it changes anything (work item 740): the changelog's opening lines say that the plugin or the server did not change where that is so, and only there |
| `scripts/commit-push.sh` | `make commit` (its `commit` step: stage every change and commit it under the message) and `make push` (its `push` step), each after the chain's five gate steps; with nothing to commit the first says so and ends well, and the second pushes what the branch is ahead of origin by, or says there is nothing to push (work item 443) |
| `scripts/backend-settings.sh` | `make backend-install`, after `db push`: the hosted settings a Supabase backend needs, one field at a time through the Management API ([Deploy the backend](../../docs/project-owner/install/deploy-the-backend.md)) |
| `scripts/gateway-install.sh` | `make gateway-install`: the hosted mail gateway of a team's Supabase project ([the mail gateway](../../docs/project-owner/configure/mail-gateway.md)) |
| `scripts/gateway-senders.sh` | `make gateway-senders`: who may write to a team's mail gateway ([mail senders](../../docs/project-owner/configure/mail-senders.md)) |
| `scripts/mail-connector-check.sh` | `make mail-connector-check`: a mail connector's send endpoint, checked from the outside against `docs/mail-connectors.md` |
| `scripts/slack-gateway-install.sh` | `make slack-gateway-install`: the hosted Slack gateway of a team's Supabase project, in two runs ([the Slack gateway](../../docs/project-owner/configure/slack-gateway.md)) |
| `cmd/brigade-muse-digest` (`go run`) | `make muse-digest` (`write`); `scripts/release-prep.sh`'s precondition (`check`) and step 4 (`write`); `make muse-plugin-check`'s second step and `release-build.yml` (`check`) |
| `cmd/brigade-skills` (Go, not a script; work item 393) | `make skills-generate` writes the five packages' skills from their one source each under `skills/`; `make skills-check` fails on a stale copy → `ci.yml`'s `fast` job, and `make test` repeats it (`internal/skillgen`). [Change a skill](../../docs/developer/change/skills.md) |
| `cmd/brigade-packages` (Go, not a script; work item 382) | `make plugin-check`, `make muse-plugin-check`, `make codex-plugin-check`, `make grok-plugin-check` and `make antigravity-plugin-check`, each `go run ./cmd/brigade-packages check <harness id>` → `ci.yml`'s `fast` job; `scripts/release-prep.sh` runs Grok Build's and Antigravity CLI's. The Muse target then runs `brigade-muse-digest check`, which verifies the Muse catalog's digest on every machine (card 114). Until work item 382 these were four shell scripts here, `plugin-check.sh`, `muse-plugin-check.sh`, `codex-plugin-check.sh` and `grok-plugin-check.sh`. `brigade-packages pin` says which release the Codex CLI and Grok Build packages are pinned to (`scripts/release-prep.sh` prints it when it starts), and `brigade-packages pin <commit>` writes a release's commit into the two marketplace files: `scripts/release-pin.sh` alone runs that (work item 424) |
| `scripts/ci/no-secrets.sh` | `make plugin-check` → `ci.yml`'s `fast` job |
| `scripts/ci/checksums-check.sh` | `make checksums-check` → `ci.yml`'s `fast` job |
| `scripts/ci/versions-apart.sh` | `make versions-apart-plugin`, `make versions-apart-oldest` and `make versions-apart-server` → `ci.yml`'s `server` job |
| `scripts/ci/advisor-lints.sql` | `make advisor-lints` → `ci.yml`'s `supabase` job |
| `scripts/ci/supabase-start.sh` | `ci.yml`'s `supabase` and `e2e` jobs, in two steps of each: `reserve` straight after the checkout, and `start` around `make supabase-start` — no `make` target (work item 437) |
| `scripts/ci/release-verify.sh` | `release-build.yml` only — no `make` target |
| `scripts/ci/release-version.sh` | `release.yml`'s `guard`, with the tag, and `release-build.yml` — no `make` target (work item 740): the packages, the catalog, the server's three files and the changelog name one version |
| `scripts/ci/release-files.sh` | `release.yml`'s `publish` — no `make` target (work item 740): the plugin's six files and the server's three are there and nothing else, and one `checksums.txt` over them |
| `scripts/ci/release-guard.sh` | `release.yml`'s `guard` job, which every other job waits on — no `make` target (work item 416, ADR 0028): the tag's commit is on `master`, `ci.yml` is green on it by `scripts/release-ci-check.sh`, and an override is read from the tag's message, where `release-prep.sh` writes the `release_over_ci` it was given |
| `scripts/ci/release-notes-lint.sh` | `release-notes.yml` and `send-release-notes.yml` — no `make` target |
| `scripts/ci/announce-release.sh` | `release-notes.yml`'s "Announce, once" step only — no `make` target |
| `scripts/ci/send-release-notes.sh` | `send-release-notes.yml` only — no `make` target |
| `scripts/ci/keepalive.sh` | `keepalive.yml` only — no `make` target |
| `scripts/server-update.sh` | an operator, by hand ([Update it with the script](../../docs/project-owner/server/keep-the-server.md#update-it-with-the-script)) — no `make` target; it sends `scripts/server-update-machine.sh` to the server's machine. `server_update_test.go` runs both against stand-ins |
| `scripts/ci/deploy-development.sh` | `deploy-development.yml` only, as `pick`, `push` and `wait` — no `make` target; `deploy_development_test.go` runs it, and `server/development/brigade-follow` with it, against stand-ins |
| `scripts/ci/bootstrap-alpine.sh` | nothing — run by hand, see its section |
| `scripts/ci/conformance-setup-supabase.sh` | nothing — passed by an adapter author to `--setup`, see its section |
| `scripts/ci/pr-guard.sh` | `.github/workflows/review-pull-request.yml`, which reads it from the pull request's base commit (`git show`), never from the checkout (work item 574), and `scripts/ci/scheduled-job.sh`'s `gate` and `land` (not `make`) |
| `scripts/ci/auto-merge.sh` | `.github/workflows/auto-merge.yml`, which reads it from the default branch through the API (work item 574, ADR 0052) — no `make` target |
| `scripts/ci/agent-leftover.sh` | `scripts/ci/scheduled-job.sh`'s `gate`, which reads it from the commit the run started on (`git show`), never from the working tree (not `make`) |
| `scripts/ci/scheduled-job.sh` | the two scheduled jobs (`update-documentation.yml`, `update-dependencies.yml`) and `review-repository.yml`, which no longer runs: `sweep` in the job of that name, `gate`, `verdict`, `decide`, `scan` and `bundle` in `work`, read there from the commit the run started on, and `land` and `open` in `land` (not `make`) |
| `cmd/brigade-docs` (Go, not a script) | `make docs-check` and `make docs-generate` (which writes `docs/developer/reference/make-targets.md` from the Makefile's help lines and `docs/developer/reference/commands.md` from `internal/cli`'s command table) → `ci.yml`'s `fast` job, `release-build.yml`, `scripts/release-prep.sh`; the same rules run in `make test` through `docs_check_test.go` |

`supabase-start.sh` has no `make` target because it is what a job puts around one: `make supabase-start` stays the
recipe, and a developer's machine needs neither the reservation nor the waits.
`release-verify.sh` and `keepalive.sh` have no `make` target on purpose, and the house does the same with its own
workflow-only scripts (`thinktech-php` runs `send-weekly-metrics.yml`, `phinx-ownership.yml` and
`permission-writers.yml`'s scripts directly and documents them in a scripts README). `keepalive.sh` needs a pair of
repository variables a developer does not have; `release-verify.sh` consumes a `dist/` directory that goreleaser
produces inside the release job and that exists nowhere else. A target for either would be one no human could usefully run.

Not documented here: `scripts/experiments/` (the promoted Phase 0 regression kit — its reports are in
`docs/experiments/` and its drivers are described there) and `scripts/injection-corpus/` (the P0-1 corpus that
`proof-headless.sh` reads).

## Required GitHub configuration

Names only. No value of any of these appears in this repository, and none may be added.

| Type | Name | Notes |
| --- | --- | --- |
| Var | `BRIGADE_AAFP_BOARD_REVIEW_TEAM_SUPABASE_URL` | The AAFP Board Review team's project url, read by `keepalive.yml`'s `keepalive-aafp-board-review-team` job. Public by design: it is one of the two values every member of a team receives. |
| Var | `BRIGADE_AAFP_BOARD_REVIEW_TEAM_SUPABASE_PUBLISHABLE_KEY` | The AAFP Board Review team's project publishable key, read by the same job. Public by design, for the same reason. |
| Var | `BRIGADE_STAGING` | Read by `ci.yml`. The `deploy-staging` job runs only when it is `true` on a push to `master`; otherwise the job is skipped. |
| Secret | `SUPABASE_ACCESS_TOKEN` | `ci.yml`'s `deploy-staging` job: the Supabase CLI's personal access token. |
| Secret | `SUPABASE_DB_PASSWORD` | `ci.yml`'s `deploy-staging` job: the staging project's database password. |
| Secret | `SUPABASE_PROJECT_ID` | `ci.yml`'s `deploy-staging` job: the staging project's ref, passed to `supabase link`. |
| Secret | `GH_ACTIONS_TOKEN` | A classic personal access token of the owner's account (`repo`, `workflow`, `read:org`), read by `claude.yml`'s `approve-fixer-runs` job, `auto-merge.yml` and the `land` job of the two scheduled jobs and of `review-repository.yml` (one step, which opens the pull request). It exists because `GITHUB_TOKEN`'s writes raise no workflow events, and it is deliberately absent from every job that runs an agent: a classic PAT cannot be scoped to one repository. |
| Secret | `CLAUDE_CODE_OAUTH_TOKEN` | The model credential for `anthropics/claude-code-action`, read by `claude.yml`, `review-pull-request.yml`, `release-notes.yml`, `send-release-notes.yml`, `experiment-windows-hooks.yml` and the `work` job of the two scheduled jobs and of `review-repository.yml`. Never reaches `auto-merge.yml` or a job that holds `GH_ACTIONS_TOKEN`. |
| Var | `SMTP_SERVER` | The mail server's host name, read by `send-release-notes.yml`. The house's names, as in `thinktech-php`. |
| Var | `SMTP_PORT` | The mail server's port, read by the same workflow: `465` for TLS from the first byte, `587` for STARTTLS, which the workflow requires (`require_tls`). |
| Var | `SMTP_FROM_ADDRESS` | The address the release-notes email is sent from, and its `to`: every reader is `bcc`. Public by nature — it is on every email. Its domain must be one the mail service has verified. The footer asks a reader to answer in order to stop the emails and no Reply-To is set, so it must be an inbox someone reads. |
| Secret | `SMTP_USERNAME` | The mail account's user name, read by `send-release-notes.yml`'s two mail steps and by nothing else. |
| Secret | `SMTP_PASSWORD` | The mail account's password, read by the same two steps. With Resend (`smtp.resend.com`, user name `resend`) it is the API key. |
| Secret | `RELEASE_NOTES_RECIPIENTS` | The list of recipients, kept by hand: addresses separated by commas, blanks or line ends, `#` starts a comment. **A secret, never a variable and never a file**: a variable is printed unmasked, and this repository and its run logs are public. GitHub never shows a secret again, so whoever changes the list sets it whole. |
| Secret | `RELEASE_NOTES_PREVIEW_ADDRESS` | Optional. Where a preview run's email goes; `SMTP_FROM_ADDRESS` when unset. A secret for the same reason. |
| Token | `GITHUB_TOKEN` / `GH_TOKEN` | The job token GitHub mints per run, never a stored secret. `ci.yml` passes it to `make checksums-check` for rule (c)'s release fallback; `release.yml`'s `publish` makes the release and pushes the image with it. |
| Ruleset | `master-pr-checks` | On `refs/heads/master`: the required status checks, named by `ci.yml` job: `fast`, `lint`, `supabase`, `e2e` and `server` (the first four since card 245, 2026-11-10, `fast`, `macos`, `reproducibility` and `supabase` before it; `server` since the first server release, work item 89, the plan's ruling 5; read from the ruleset on 2026-11-22, work item 397). `windows` is not required. It is what `auto-merge.yml`'s `--auto` waits for. A required name that no job reports blocks every pull request, and a job the ruleset does not name gates nothing, so change `ci.yml`'s job names and this ruleset together (`gh api repos/<owner>/<repo>/rulesets`). |
| Setting | Fork pull request approval policy: `first_time_contributors_new_to_github` | Actions → General → "Approval for running fork pull request workflows from contributors", at the repository and the organization (`gh api …/actions/permissions/fork-pr-contributor-approval`), set 2026-09-16 (card 22, item 2; P14-2). The policy exists only on public repositories and gates the *actor* of the pull request event, and the fixer's push never earns a merged commit under its own login (every merge is a squash authored by the owner), so under GitHub's default `first_time_contributors` every fixer push held `ci` and `review pr` at `action_required` until a human approved them (runs 34619166858, 34778601684). **Measured 2026-09-17 (PR #22, push `e849247`, login `github-actions[bot]`): the bot is held under this policy too**, so the setting is not the lever; it stays because it gates nothing the loop needs. Since 2026-09-19 `claude.yml`'s `approve-fixer-runs` job approves the held runs itself with `GH_ACTIONS_TOKEN` (P14-2). |

**The Supabase secret key, the service-role key and the Supabase personal access token are never a variable or a
secret of `ci.yml`, `release.yml`, `keepalive.yml` or `send-release-notes.yml`, and never reach the adapter, the
plugin or this repository.** `SUPABASE_ACCESS_TOKEN` above is scoped to the staging deploy job of a workflow that is skipped
until an administrator opts a staging project in. `scripts/ci/no-secrets.sh` fails the build on a JWT-shaped
string or an `sb_secret_` key anywhere in the tracked tree, in `plugin/`, or in a built binary.

The first keep-alive pair, `BRIGADE_SUPABASE_URL` and `BRIGADE_SUPABASE_PUBLISHABLE_KEY` (the appshapes-brigade
project's), was set on this repository on 2026-09-05, and `keepalive.yml`'s first *green* run against a hosted
project is run `33942302844`. It was not the first run: the three before it that day reached the project and were
red — two on `anonymous_provider_disabled` (HTTP 422) until the owner enabled anonymous sign-ins, and one on the
unexposed `brigade` schema's `406 PGRST106` until rung 3 was taught to warn rather than fail. That job went on
2026-11-14 (work item 331) and its pair on 2026-12-13 (work item 330); thinktech-brigade's pair went on
2026-12-12 and its job on 2026-12-13 (work item 330). Each job left reads its own pair, named in the table above; where a pair is unset (any fork),
its job is a green no-op that says so on the run page. `docs/project-owner/install/keep-alive.md` carries the
administrator's procedure for setting one.

## `scripts/proof.sh`

The Phase 4 vertical proof (P4-1): no LLM and no Claude Code process, but the real bundled Supabase adapter, the
real `brigade hook session-start`, the real `brigade send` and the real detached watcher in `--sink` mode,
against the local Supabase stack.

Invoked by `make e2e`, which builds first and wraps the run in the Makefile's `$(unclaude)` environment strip.
`ci.yml`'s `e2e` job runs `make e2e` with `BRIGADE_COVER=1` and `GOCOVERDIR` set, so the run contributes
coverage across the process boundary.

Needs: a running local stack (`make supabase-start supabase-env`), plus `jq`, `perl`, `pgrep` and either
`sha256sum` or `shasum`. Its constants block is joined to the Go and SQL sources by `proof_test.go`.

## `scripts/proof-live.sh`

The live proof (work item 415): one interactive Claude Code session, started in tmux with this checkout's plugin
and the built binary, sits idle in a throwaway project whose team is on the fs adapter. A second member's
session, driven through the real hook, sends it one message, and the idle session answers through `brigade
send` with no key pressed. The script asserts the registration with an inbox socket, the watcher, the accepted
message, the reply in the team's store and that the reply names the message. **It spends a few model calls.**

Invoked by `make proof`, after `make e2e`. Never by CI. Needs `make build`, a logged-in `claude`, `tmux`, `jq`
and `git`; no local stack and no Docker. The evidence goes under `.ignored/proof-live/<UTC stamp>/`.

## `scripts/proof-headless.sh`

**Retired from `make proof`** (work item 415, 2026-11-22): its live run was written for the store layout of before 2026-09-08 and stops in its provisioning, so it refuses to start. Kept as the driver of its experiment report; the subcommand below still runs.

The headless half of the Phase 4 proof (P4-2): two real `claude -p` sessions against the local stack through the
bundled adapter, then the P0-1 injection corpus posted into fresh receiving sessions. **It spends real model
tokens.** `scripts/proof-headless.sh judge <evidence-dir>` re-scores saved artefacts without any model call, and
that subcommand is what `proof_headless_test.go` exercises in `make test`.

Was invoked by `make proof` (link 2 of 4) until work item 415. Never by CI. Needed a logged-in `claude`, a
running local stack, `jq`, `perl`, `pgrep` and `sha256sum` or `shasum`.

## `scripts/proof-idle-wake.sh`

**Retired from `make proof`** (work item 415, 2026-11-22): its live run was written for the store layout of before 2026-09-08 and stops in its provisioning, so it refuses to start. Kept as the driver of its experiment report; the subcommand below still runs.

The idle half of the Phase 4 proof (P4-3): real `claude -p` sessions that sit idle with stdin held open and are
woken through the shipped path — `brigade send` → the bundled Supabase adapter → the local stack → the
receiver's own detached `brigade watch` → socketpost → Claude Code's inbox socket. **It spends real model
tokens.** `scripts/proof-idle-wake.sh wake <evidence-dir>` re-scores saved artefacts with no model call, and is
what `proof_idle_wake_test.go` exercises.

Was invoked by `make proof` (link 3 of 4) until work item 415. Never by CI. Same dependencies as
`proof-headless.sh`, plus `mkfifo`.

## `scripts/proof-crash-resume.sh`

**Retired from `make proof`** (work item 415, 2026-11-22): its live run was written for the store layout of before 2026-09-08 and stops in its provisioning, so it refuses to start. Kept as the driver of its experiment report; the subcommand below still runs.

The crash half of the Phase 4 proof (P4-4): a real `claude -p` receiver is SIGKILLed, five messages are sent
while it is down, and `claude -p --resume <native id>` re-attaches to the same Brigade session and catches up on
all five exactly once. **It spends real model tokens.** `scripts/proof-crash-resume.sh catchup <evidence-dir>`
re-scores saved artefacts with no model call, and is what `proof_crash_resume_test.go` exercises.

Was invoked by `make proof` (link 4 of 4) until work item 415. Never by CI. Same dependencies as
`proof-idle-wake.sh`.

## `scripts/harness-smoke.sh`

The headless harness smoke of P3-7: one real `claude -p` session with the real plugin, the real hooks, the real
detached watcher and the fs adapter as the backend, driven from a second principal in this script's own terminal
environment. It proves the wiring no unit or e2e test can — that Claude Code fires the plugin's hooks and that
the model reaches `brigade` on the Bash tool.

Invoked by `make harness-smoke`, which builds first and wraps the run in `$(unclaude)`. Never by CI. Needs a
logged-in `claude`, `jq` and a built `bin/brigade`.

## `scripts/release-prep.sh`

The release sequence of plan 7.7, in five steps and a sixth after the tag: pin the packages and the server
to the version, rebuild and re-checksum the cross-compiled binaries, commit through the push chain, then tag
`v<version>` and push the tag — which is what fires `release.yml`.

Since work item 399 (ADR 0015) the sequence stands on CI. `scripts/release-ci-check.sh <full sha>` reads the
newest run of `ci.yml` on a commit with `gh`, waits while it is in progress, prints it, and exits 0 over a green
one alone. The release asks it before anything is changed, about the commit it starts from, and again between
the push of the release commit and the tag, about that commit. Over a red or a missing run it stops, unless `release_over_ci` names the red run's id, or the commit
that has no run as `missing:<sha>`: the owner's override, which a session passes only on his word (`docs/agent/repository/releasing.md`).
After a stop with the release commit pushed, the same command again goes on from the check. The machine that
releases therefore needs `gh`, logged in. After the second check `scripts/release-build-check.sh` has GitHub build everything the release
carries from that commit, with nothing published, and only a green build is tagged (work item 740, ADR 0110).

Invoked by `make release version=X.Y.Z work_item=<n> [branch=<name>]`, the number of the release's work item on
the team's Brigade Board naming the release commit (`<work item>: Release X.Y.Z`); `card=<n>`, the number's
earlier name, is still accepted with the same meaning, and the two are refused when they disagree. It refuses to
run without one, on a dirty tree, refuses any branch but `master` unless `branch=` is passed, and refuses to
rewrite a published tag, because `plugin/bin/checksums.txt` is a compatibility surface for every plugin installed
from that commit.

Needs `git`, the Go toolchain named by `go.mod` and `bin/goreleaser` (`make setup-goreleaser`, which needs `gh`).
When the tree carries the Muse Code package, step 4 runs `go run ./cmd/brigade-muse-digest write`, which computes
the package digest of `muse/brigade/` as Muse does (`internal/musedigest`, card 114) and writes it into
`marketplace.json`, the catalog `muse plugins marketplace add brigade appshapes/brigade` reads (card 115). Muse
Code is not needed on the release machine.

A sixth step follows the tag since work item 424 (ADR 0030; Claude Code's file joined it with work item 543, ADR
0048): `scripts/release-pin.sh <version>` waits until `release.yml` has published the release (`gh release view`,
and `release.yml`'s run on the tag's commit, which stops the wait when it ended in anything but success), writes
the tag's commit into `.claude-plugin/marketplace.json`, `.agents/plugins/marketplace.json` and
`.grok-plugin/marketplace.json` with `go run ./cmd/brigade-packages pin <commit>`, and pushes that through the
push chain as `<work item>: Point the Claude Code, Codex CLI and Grok Build packages at <version>`. Those three
harnesses read their marketplace file from `master` and take the package at the commit it names, so this commit
is what gives their members the release; until it lands they stay on the release before. `make release-pin
version=X.Y.Z work_item=<n>` runs the step by itself: it ends at once where `origin/master` has the pin, and
finishes a run that stopped with the three files written or with the commit made and not pushed. A pre-release moves nothing.

`DRY_RUN=1` is the rehearsal form, and it is **not** side-effect free: steps 1-3 run for real — step 1 rewrites
`plugin/bin/VERSION` and `plugin/.claude-plugin/plugin.json` — and only steps 4 to 6 are printed instead of run.
Rehearse on a throwaway branch and restore `plugin/` afterwards:

```sh
git switch -c rehearsal/local
DRY_RUN=1 scripts/release-prep.sh 0.0.1-rc2 rehearsal/local
git checkout -- plugin/ && git switch master && git branch -D rehearsal/local
make checksums-check          # must be green again, with VERSION back at 0.0.0
```

## The package check: `internal/packagecheck`, `cmd/brigade-packages`

One check of the five harness packages (work item 382), in Go: what the packages share is written once (the
allow-list of files, the three assets equal to `plugin/bin`'s, the bootstrap's mode in git, the version the
manifest declares, the shells the scripts parse under, that no skill declares `disable-model-invocation`, and that no skill's
`description` is over 1,024 characters as a loader reads it, which is the length a host may refuse: work item 306,
with the limit and each host's source beside `DescriptionLimit` in `description.go`), and
what a package has of its own is in a file of its own (`claude.go`, `muse.go`, `codex.go`, `grok.go`, `antigravity.go`). It
was four shell scripts in this directory, and each refusal kept its words and its test: the cases of `checks_test.go`,
`muse_plugin_check_test.go`, `codex_plugin_check_test.go`, `grok_plugin_check_test.go` and
`antigravity_plugin_check_test.go` run it in process on fixture trees. `go run ./cmd/brigade-packages check <harness id>` checks one package, with the id of
`docs/harnesses.json`; with no id it checks every package the registry lists, and a test fails while the registry
lists a harness the check has no rules for.

The plugin's checks keep the numbers the script gave them, which the rule files, `docs/security.md` and the tests
name them by ("check 9", "check 10"; the description's length is 11); the comment at the head of
`internal/packagecheck/claude.go` lists them.
The check prints no number.

For `plugin/`, the static checks of the shipped plugin tree: the `plugin/` file allowlist, mode `100755` in git for
`plugin/bin/brigade`, `plugin/bin/VERSION` == `plugin/.claude-plugin/plugin.json`'s `"version"`, no `.mcp.json`
and no `mcpServers`/`channels`, exec-form hooks whose command paths exist and are executable, `sh -n` on the
bootstrap under `sh`, `bash` and `zsh`, and `shellcheck -s sh` over `plugin/bin/brigade`, `scripts/ci/*.sh` and
`scripts/*.sh`. It exits on the first failure and prints one `ok:` line per check.

Invoked by `make plugin-check` (which then runs `no-secrets.sh`) → `ci.yml`'s `fast` job. `make test` runs the
same check on the real repository on a developer's machine, and leaves it to that step where `CI` is set.

Needs `shellcheck` for check 9. Without it the check warns and skips locally, but **dies** when `CI` is set — the
Ubuntu runner preinstalls it, so a missing shellcheck there is a real failure. CI's runner (GitHub's
`ubuntu-24.04` image since ADR 0043, Blacksmith's from P5-17 until then) has shellcheck 0.9.0 — printed by `ci.yml`'s `fast` job in its
"Runner image inventory" step on every run; re-pin this paragraph and docs/agent/repository/gates.md's when it changes — and a current
macOS `brew` has 0.11, and the two disagree; before pushing a change to any shell file run both:

```sh
shellcheck -s sh <file>                                                    # 0.11, local
docker run --rm -v "$PWD:/mnt" -w /mnt koalaman/shellcheck:v0.9.0 -s sh <file>
```

## `scripts/ci/no-secrets.sh`

The secret scan, and the only one in the tree. It fails, naming file and line, on a JWT-shaped triple or an
`sb_secret_`-shaped key anywhere in the tracked text, under `plugin/`, or inside a built binary, and
additionally on the service-role role NAME appearing in a `plugin/` text file (the role name is not a key, but
nothing hand-written and shipped to a user's machine has any business naming it). It prints the number of files it scanned,
so a run that read nothing is visible instead of vacuously green.

Invoked by `make plugin-check` → `ci.yml`'s `fast` job. No dependencies beyond POSIX `sh`, `git` and `grep`.

## `scripts/ci/checksums-check.sh`

Closes the release loop on every commit. It reads `plugin/bin/VERSION` and then checks that (a)
`plugin/.claude-plugin/plugin.json` pins the same version, (b) `plugin/bin/checksums.txt` matches a fresh
cross-compile, and (c) it also matches the published release's assets. In the pre-release state (`VERSION` =
`0.0.0`) it instead requires `plugin/bin/checksums.txt` to be **empty** and skips (b) and (c).

Invoked by `make checksums-check`, which depends on `make cross` and passes it the fresh
`dist-cross/checksums.txt` → `ci.yml`'s `fast` job, with the job's `GITHUB_TOKEN` in `GH_TOKEN`.

Needs the Go toolchain (through `make cross`) and, for rule (c) only, `gh`. In the pre-release state it never
reaches the `gh` call.

## `scripts/ci/versions-apart.sh`

Holds that a server and the plugins of its members can be updated in any order (work item 741). A member who updates
first runs this commit's plugin on the released server; an operator who updates first has released plugins on this
commit's server. The script runs these pairs, each with the end-to-end tests that `make server-test` names in the
Makefile of the plugin's side:

- `plugin [<tag>]`: downloads the newest released server for this machine, or that release's, holds it against its release's `checksums.txt`, and
  runs this tree's tests on it. Without a tag it also starts that server on what this tree's server left, by the ignored test
  `the_last_released_server_starts_on_what_this_build_left` in `server/crates/brigade-server/tests/stored.rs`.
- `server <file>`: checks the newest plugin release's tag out into a temporary worktree and runs that tag's own tests on
  the server in `<file>`.

It says which two versions it ran, and `FAILED:` with the same two when a test fails. A test of something that no
released server has yet calls `needsServer(t, "<the version that brings it>")` (`internal/harness/e2e/rest_test.go`): the
first form leaves it out and says so on a server from before that version. The second form leaves nothing out.

Invoked by `make versions-apart-plugin`, `make versions-apart-oldest` (the oldest server that is promised to work, ADR
0112) and `make versions-apart-server` → three steps of `ci.yml`'s `server` job, with the
job's token in `GH_TOKEN`. Needs `git`, `go`, `gh` and `sha256sum` or `shasum`. It runs on Linux and on a Mac, for whose
processors servers are released.

## `scripts/ci/advisor-lints.sql`

Local mirrors of ten Supabase Security Advisor lints. Every query collects findings into a temp table and a
final `DO` block raises — so `psql` exits non-zero — on any finding not on the documented expected list, and
also on any expected finding that has gone missing, so a lint that silently stopped detecting is caught too.

Invoked by `make advisor-lints`, which pipes it into `psql -v ON_ERROR_STOP=1` **inside** the
`supabase_db_brigade` container, so no host `psql` is needed → `ci.yml`'s `supabase` job.

Needs the local stack running (`make supabase-start`) and `docker`.

## `scripts/ci/supabase-start.sh`

The start of the local Supabase stack in `ci.yml`'s `supabase` and `e2e` jobs, made to stand up to a port of the
stack that something else on the runner holds (work item 437). `make supabase-start` is still the one recipe
that starts the stack, on a developer's machine and in CI; this script is what the two jobs put around it.

**What Docker says when it refuses**, as it did four times in about 200 starts of the two jobs between
2026-11-22 and 2026-11-24, about a second into `supabase start` and before any test:

```
failed to start docker container "supabase_db_brigade": Error response from daemon: failed to set up container
networking: driver failed programming external connectivity on endpoint supabase_db_brigade (…): failed to bind
host port for 0.0.0.0:54322:172.18.0.2:5432/tcp: address already in use
```

**Why.** The stack's ports (54320 to 54329, `supabase/config.toml`) lie inside the range Linux gives to outgoing
connections (`net.ipv4.ip_local_port_range`, 32768 to 60999). Every connection the runner makes takes a port of
that range and keeps it while it is open and for a minute after it closed. While one sits on 54322, the
database's port and the first the stack asks for, Docker's bind is refused with that message. This was shown on
Docker 28.0.4, the runner's version, with an open connection and with a closed one; that it is what happened
on the runner is inferred, because the four logs name the port and not its holder. The fault is not the
provider's: any Linux runner does this.

**What the script does about it**

- `scripts/ci/supabase-start.sh reserve` takes every port `supabase/config.toml` names out of the kernel's range
  (`sudo sysctl -w net.ipv4.ip_local_reserved_ports=…`, keeping what was reserved before), so no connection made
  from then on lands on one. It is the step after the checkout, which brings the script, and before the steps
  that download the most. It prints the range, how many of its ports are held at that moment and by what any of
  the stack's is. Where it cannot reserve (the setting is refused, or the machine is not Linux) it says so in a
  `::warning::` and exits 0.
- `scripts/ci/supabase-start.sh start <command>` runs the command, in the jobs
  `make supabase-start supabase=supabase`. When the command fails and a line of its output has
  `address already in use` and names a port of the stack (`:54322`): a `::warning::` with Docker's words, then
  the sockets that hold that port as `ss` prints them (state, peer and process), a wait of 35 seconds, and the
  command again. At most three attempts, so the last begins 70 seconds after the first failed, when a
  connection that was closed by then has given its port back. A start that passes at a later attempt says so in
  a `::warning::`, which the run's page shows though the job is green. When the third attempt is refused too, an
  `::error::` and exit 1: the job is red, and the lines above the error name what held the port. A port held by
  a connection that stays open ends this way.
- Any other failure of the command is not tried again, a migration that does not apply for one, or the same
  words about something that is no port of the stack: the script ends at once with the command's exit status.

No test is run again and no test's timing changes. That leaves one start of the `supabase` job outside `start`:
the adapter's fault test stops the stack and starts it again with `make supabase-start`
(`internal/adapters/supabase/fault_integration_test.go`), and only the reservation keeps a connection off the
ports for that one.

**What a start that waits costs.** Two refused attempts and two waits before the one that starts the stack:
1.9 minutes, an attempt refused at the API's port counted as 20 seconds. The sums beside the `supabase` job's
`timeout-minutes` and its gateway step in `ci.yml` count it in (`e2e` runs no `go test` and has no sum): change
`SUPABASE_START_ATTEMPTS` (3) or `SUPABASE_START_WAIT_SECONDS` (35) and do those sums again. On that path a job
also runs past the five minutes that CI's shape asks of each job, where it was red before.

**When a run shows the warning**, read the `supabase-start:` lines under it: the socket's peer address and
process say whose connection it was, which the four sightings before this script could not.

Needs `sudo`, `sysctl` and `ss` for the Linux half, all on the Ubuntu runner. Without `sysctl` or `sudo`,
`reserve` warns; without an `ss` that answers, both verbs say that they cannot see what is held, and `start`
still tries again.

### Run locally

```sh
# the start as the jobs run it; on macOS nothing is reserved and no holder is printed
scripts/ci/supabase-start.sh start make supabase-start
# the refusal, without Docker: three attempts a second apart, then exit 1
SUPABASE_START_WAIT_SECONDS=1 scripts/ci/supabase-start.sh start sh -c 'echo "address already in use"; exit 1'
```

## `scripts/ci/release-verify.sh`

The release job's last gate: the binaries goreleaser has just built must be byte-identical to the ones
`plugin/bin/checksums.txt` pins, or nothing is published. Only the hash columns are compared, sorted —
goreleaser and `make cross` agree on hashes but need not agree on line order, and the asset-name column is
checked by `checksums-check.sh` rule (b) against the version instead.

Invoked by `.github/workflows/release-build.yml` only, as
`scripts/ci/release-verify.sh dist/checksums.txt plugin/bin/checksums.txt`. There is no `make` target: the `dist/`
directory it reads exists only inside the release job. `checks_test.go` proves each of its refusals fires.

### Run locally

```sh
# only meaningful against a real goreleaser dist/, e.g. after `bin/goreleaser release --snapshot --clean`
scripts/ci/release-verify.sh dist/checksums.txt plugin/bin/checksums.txt
```

## `scripts/ci/release-notes-lint.sh`

The deterministic half of the release-notes gate: `release-notes-lint.sh <notes-file> <tag>` refuses a drafted
set of notes that names a `/brigade:<skill>` the plugin does not have (read from `plugin/skills/` and
`plugin/commands/` of the checkout), a `brigade <verb>` the CLI does not have, or an asset that did not ship;
that leaves a shipped asset unnamed; that never names the released version or says "Unreleased"; that carries
a placeholder or anything secret-shaped; or that lacks the changelog's "who must act" lines. One `FAIL:` line per finding (the writer's fix cycle reads them back),
`ok:` lines for what passed, exit 1 on any finding. Born of the v0.5.0 notes, which named a `/brigade:sessions`
skill that had not been written yet. That skill exists now, so the tree-reading test derives a name the checkout
does not carry (`absentSkill`) rather than hard-coding one — a literal there went stale the day the skill landed.

**Who must act** (work item 418). Where the version's section of `CHANGELOG.md` opens with `**Who must act**`
and its three lines (a Team Member, a Team Admin, a Project Owner; the rule is in
[documentation.md](../../docs/agent/repository/documentation.md)), the four lines of the notes after the first
are those four: in the changelog's words, each bullet on one line, because the changelog wraps them and a
release page shows a newline as a break. The first line is the whole first sentence, and a blank line stands
before the four and after them, without which a release page runs them into the text around. One difference passes: a line that points to an entry as `below` may
say `in [the changelog](https://github.com/appshapes/brigade/blob/master/CHANGELOG.md)` for that word, since
the notes need not keep the entry under its title. A finding prints the four lines it wants after `want: `, so
the fix is a copy. A section that does not open with the lines asks nothing; a changelog that cannot be read or
has no section for the version, or an opening that says who must act and is not that heading and the three
lines in their order, is a finding of its own, because the script then cannot say what the notes are held to. The lines are held to every other check as the rest of the
notes are: one that trips a check is wrong in the changelog, and is mended there and the workflow dispatched
again, which reads `master`'s head. `TestReleaseNotesCanCarryTheChangelogsNewestLines` puts the newest section's
lines through the script, so that such a line is seen before the release is cut. One name may be an older release's
(work item 750): a file in the download address of the release that shipped it, when the changelog has that address. `BRIGADE_NOTES_CHANGELOG` names another file for the tests. The workflow's
four prompts carry the same order from one text, the job's `NOTES_ORDER`, and
`TestTheNotesWorkflowSaysTheOrderOnce` holds that each does and that none says an order of its own: a reviewer
whose prompt put a user of the plugin first asked for the lines to be moved, and one fix cycle cannot settle
an order two prompts disagree on.

With `BRIGADE_NOTES_KIND=email` the file is the release-notes email of `send-release-notes.yml` and `<tag>` is the
newest release it covers: it is not held to the "who must act" lines, which its brief turns into a section in
the reader's words; the asset checks are skipped (an email lists none, and `BRIGADE_NOTES_ASSETS` is not
read) and three are added — the email carries nobody's address; no card, work item or plan row, which the changelog it is
composed from is full of; and the draft renders, read in `-check` mode by the email's renderer
(`cmd/brigade-release-email`, the path in `BRIGADE_EMAIL_RENDERER`, card 73), which knows the shape the writer's
brief asks for and nothing else, so a table, a quote, raw HTML, a nested list, a relative link or an image the
checkout does not have under `docs/email/` is a finding with its line rather than a surprise in the inbox.

Invoked by `.github/workflows/release-notes.yml` after each draft, and by `send-release-notes.yml` after each draft
of the email — no `make` target. The release-notes workflow derives the two
lists from the truth itself and passes them in the environment: `BRIGADE_NOTES_COMMANDS` from `brigade --help`
of a fresh build and `BRIGADE_NOTES_ASSETS` from `gh release view --json assets`; `BRIGADE_NOTES_SKILLS`
overrides the tree for the tests. `scripts/ci/release_notes_lint_test.go` runs it on fixtures with a passing
control beside every refusal.

Needs `sh`, `grep`, `sed`, `sort`, `awk`, `tr`, and for the email kind the built renderer.

## `scripts/ci/announce-release.sh`

The "Announce, once" step of `release-notes.yml` (work item 403): it tells the members that a release is out, in
one issue titled `<version> is out — run /brigade:update`, and it keeps that issue the only announcement open.
Nothing closed one before: on 2026-11-22, 71 of the repository's 74 open issues were announcements, from 0.5.0
on, and the three that needed an answer were lost under them.

1. **It opens the announcement once.** It lists the issues the bot opened, open and closed, through the issues
   endpoint and compares titles exactly; an issue with this release's title skips the opening. The listing is
   never the search index, which lags a write (v0.6.1's two runs each opened one, #10 and #11). A higher
   version that is already announced skips the opening too: a dispatch by hand for an older tag rewrites that
   tag's notes and announces nothing.
2. **It closes the earlier ones**: every open announcement of a version below the highest one announced, this
   release's included, read from the issues as they are after the opening. On a release that is each earlier
   one. On a dispatch by hand for an older tag it is still the older ones, so the newest release's
   announcement is never the one closed. Versions compare as numbers (0.9.0 is below 0.10.0). A tag with more
   after its three numbers, a release candidate, announces itself and closes nothing; its announcement is
   closed by the release of its version or of a later one. No plugin release has been one so far.

It closes only an issue the bot opened whose whole title is the announcement's form: never a person's issue,
never a work order, never an issue that names a version in passing. It writes no comment on what it closes. An
API error fails the step before anything is written where it can; the notes are published either way, and a
dispatch for the same tag does again whatever was left.

### Run locally

`plan` reads the issues and prints what the step would open and close, and writes nothing:

```sh
RELEASE_TAG=v0.58.0 GITHUB_REPOSITORY=appshapes/brigade scripts/ci/announce-release.sh plan
```

Without `plan` it opens and closes, with whatever `gh` is logged in as: that is the release's own step, not
something to try. `scripts/ci/announce_release_test.go` runs it against a `gh` that answers the listing from a
file and records every write. Needs `sh`, `gh` and `jq`.

## `scripts/ci/send-release-notes.sh`

The four deterministic steps of the release-notes email (card 43). The agents of `send-release-notes.yml` write
the text; this script decides what cannot be left to them, from GitHub's own record.

- `window` — which releases the email covers: those published after the last email and up to the run's own start.
  The last email is the newest successful run of the workflow in which the step `Send to the recipients`
  concluded `success`, so a preview, a run with nothing to send and a failed run leave the mark where it was. No
  such run: the last seven days, counted back from the run's own start. The mark is believed only when the
  history accounts for every run after it (work item 401): GitHub removes a run when the repository's retention
  period ends, 90 days for a run made from 2026-11-22 on and seven for one made before, and a run that is gone
  may have sent a later email. A run of the workflow whose number is missing between the mark and this run
  (`GITHUB_RUN_NUMBER`), one that is listed without any step and one that goes while it is read are not
  accounted for, and neither are the runs beyond the hundred newest, which is as far as the check reads: the run
  warns, says which, and takes the last seven days, or starts at the newest mark that is left when that is
  newer. With no mark left at all it counts the numbers from the workflow's first run and warns the same way
  when one is missing.
  `BRIGADE_EMAIL_FROM` (the `from` input) overrides all of it and is inclusive. It lays
  out the sources the agents read: each release's published notes and the changelog's sections for them. Drafts,
  pre-releases and tags that are not `vX.Y.Z` are never covered.
- `adopt` — takes the draft of an earlier run in place of a new one, so that what was previewed is what is sent.
  Every run writes a new draft, and the gate can approve one and refuse the next. It refuses unless that run is a
  successful run of this workflow on the default branch, its review says `APPROVED`, and it covered the very
  releases this run covers. The workflow downloads that run's artifact first; the lint runs on the adopted draft
  as on any other.
- `recipients` — who receives it: the list in `BRIGADE_EMAIL_RECIPIENTS` (the secret `RELEASE_NOTES_RECIPIENTS`).
  An entry that is not one plain address is refused, not cleaned; an address is lower-cased and counted once.
  Every address is registered as a mask (`::add-mask::`) before anything can print it, and the output carries
  counts only. It makes no request.
- `finish` — puts the footer under the approved draft: where the release notes are, why the reader received the
  email, and that answering it stops it (`email.md`, the text part). Then renders `email.html`, the HTML part
  (card 73), with the renderer `BRIGADE_EMAIL_RENDERER` names — `cmd/brigade-release-email`, a dev-only Go
  command with no dependency outside the standard library — from `email.md` and `window.txt`: a 600 px card on
  a grey page, the plugin icon and the run's date in the masthead, the version range as the title, each `###`
  item with a chip that links to its release, inline code as chips, fenced blocks as dark terminal cards with
  their label, "Before you update" as a callout, the demo video's card, the footer in grey. Inline styles only,
  no `<style>`, no web font, refused over 100 KB (Gmail clips at 102). Every image — the icon, and any
  `docs/email/` file the draft names — is served from the repository at `GITHUB_SHA`, so an email never changes
  under its reader. The renderer refuses what the brief's shape forbids; the lint ran it on the draft already,
  so a refusal here fails the step and nothing is sent.

Invoked by `.github/workflows/send-release-notes.yml` only. There is no `make` target: a developer does not have
the list. `send_release_notes_test.go` runs every mode against a fake API, `finish` with the real renderer built
by the test; the renderer's own tests are `internal/releaseemail`.

The pictures a draft may name are the files of `docs/email/`, made at release time by the rules of
[`docs/email/README.md`](../docs/email/README.md): `make email-picture version=<x.y.z> slug=<slug>` captures one,
the change's CHANGELOG entry names it, and `brigade-release-email -images` (`make email-pictures-check`, and
`make test` through the renderer's tests) checks the name, the size and that every picture and every picture
line point at each other.

Needs `curl`, `jq` and `awk`, for `finish` also `date`, `wc` and the built renderer, and for `window` and `adopt` the
job token in `GH_TOKEN`, which reaches `curl` through a `0600` header file and never on argv. No response body is
ever printed.

To see the HTML of a draft on this machine:

```sh
go build -o .ignored/brigade-release-email ./cmd/brigade-release-email
.ignored/brigade-release-email -in .ignored/release-notes-email/email.md -window .ignored/release-notes-email/window.txt \
  -out .ignored/release-notes-email/email.html -repo appshapes/brigade -commit "$(git rev-parse HEAD)" -date "$(date -u +%Y-%m-%d)"
.ignored/brigade-release-email -check -in .ignored/release-notes-email/notes.md      # the lint's reading of a draft
```

### Run locally

```sh
# which releases an email starting at 0.5.0 would cover, and its sources; reads only
GH_TOKEN="$(gh auth token)" GITHUB_REPOSITORY=appshapes/brigade BRIGADE_EMAIL_DIR="$PWD/.ignored/release-notes-email" \
BRIGADE_EMAIL_FROM=v0.5.0 scripts/ci/send-release-notes.sh window
```

### Trigger the workflow manually

```sh
gh workflow run send-release-notes.yml -f audience=preview -f from=v0.5.0      # the draft is attached to the run
gh workflow run send-release-notes.yml -f audience=recipients -f from=v0.5.0   # writes a new draft and sends it
gh workflow run send-release-notes.yml -f audience=recipients -f from=v0.5.0 -f draft_run=<the preview's run id>   # sends what was previewed
gh run list --workflow send-release-notes.yml --limit 1
```

## `scripts/ci/keepalive.sh`

Keeps a hosted Supabase project out of the Free plan's inactivity pause (P5-0). The script itself is
single-project — it reads one url and one publishable key — and `keepalive.yml` runs it once per project, each
job mapping that project's own variable pair onto these two names. It climbs four rungs and
prints one line for each: (0) configuration — both variables unset is a `::notice::` and exit 0, exactly one set
is exit 1; (1) reachability, `GET /auth/v1/health` with retries; (2) the database write, `POST /auth/v1/signup`,
an anonymous sign-up that inserts into `auth.users` and is the activity Supabase actually counts; (3) the Data
API, `POST /rest/v1/rpc/my_team_ids`, where PostgREST's own "not there yet" answers (`PGRST106`, `PGRST202`) are
a `::warning::` rather than a failure until P5-1 applies the migrations to the hosted project; (4) sign-out,
`POST /auth/v1/logout?scope=global`, a warning at worst.

Invoked by `.github/workflows/keepalive.yml` only, once per hosted project. There is no `make` target: the repository variables it
needs are not a developer's to have.

Needs `curl` and `jq`, both preinstalled on the Ubuntu runner, and one variable pair from the table above. The access token
rung 2 mints and the publishable key reach `curl` through `0600` header files (`-H @<file>`) and never on argv —
a runner's `ps` and the Actions debug log both see argv. No response body is ever printed.

### Run locally

```sh
# the AAFP Board Review team's pair
BRIGADE_SUPABASE_URL="$(gh variable get BRIGADE_AAFP_BOARD_REVIEW_TEAM_SUPABASE_URL)" \
BRIGADE_SUPABASE_PUBLISHABLE_KEY="$(gh variable get BRIGADE_AAFP_BOARD_REVIEW_TEAM_SUPABASE_PUBLISHABLE_KEY)" \
scripts/ci/keepalive.sh
```

### Trigger the workflow manually

```sh
gh workflow run keepalive.yml
gh run list --workflow keepalive.yml --limit 1
```

## `scripts/ci/bootstrap-alpine.sh`

The third leg of the bootstrap test matrix (plan 6.2, P1-8): `plugin/bin/brigade` under busybox `ash`, with
busybox `wget` and busybox `sha256sum` and no `curl` at all. `internal/harness/bootstrap` covers the host's
`/bin/sh` (and `dash` where present) with `curl` and `shasum`, and `ci.yml`'s `fast` job runs that same test on
Ubuntu; this script covers the toolset neither can ever exercise on a developer's macOS box.
`internal/harness/bootstrap/doc.go` and `bootstrap_test.go`'s `dash` skip both name it as the documented manual
procedure.

**Nothing invokes it, and that is deliberate.** A `make` target would put a Docker dependency in the Makefile
that `make test` must never acquire — `make test` staying Docker-free is one of the constraints no convention
may override — while CI already shellchecks the file through `make plugin-check`'s glob. It is run by hand:

### Run locally

```sh
scripts/ci/bootstrap-alpine.sh        # LOCAL ONLY -- not run by CI; needs a working docker
```

Needs `docker`. Everything else is built inside the container: `plugin/bin/brigade` is mounted read-only, every
fixture is created in the container, and the fake release asset is served over loopback by busybox `httpd`, so
the run touches neither the network nor anything on the host. Three cases, one PASS/FAIL line each: a cold-cache
first run, a warm-cache second run with the served asset deleted first (so success proves it made no request),
and a wrong checksum (exit 11, nothing installed).

## `scripts/ci/conformance-setup-supabase.sh`

The conformance suite's `--setup` hook for the bundled Supabase adapter (plan 9.2, P2-6): the documented
out-of-band alternative for a backend whose principals are provisioned elsewhere. The suite runs it once per
fixture principal — a, b, then c — in that principal's from-scratch environment, and expects the three profiles
to come out joined: a and b in one team, c in another.

**Nothing invokes it, and that is deliberate.** `make test-integration` stopped passing `--setup`: with the
`BRIGADE_SUPABASE_URL` / `BRIGADE_SUPABASE_PUBLISHABLE_KEY` pair in the environment, `team create` and
`team join` bind an empty profile themselves, so the suite provisions its own teams, learns the join secret and
**runs** C-28 and C-40 instead of skipping them. The reasoning also sits on the `test-integration-conformance`
recipe in the Makefile and on the corresponding step of `ci.yml`'s `e2e` job. The file survives because it
stores the out-of-band
procedure an adapter author would otherwise have to reconstruct, and because deleting it would quietly shrink
`make plugin-check`'s shellchecked set.

### Run locally

```sh
bin/brigade-conformance --env SUPABASE_URL=… --env SUPABASE_PUBLISHABLE_KEY=… \
  --setup scripts/ci/conformance-setup-supabase.sh --adapter bin/brigade -- adapter supabase
```

## Drift tests

`scripts/ci/*_test.go` is package `ci_test` and runs in `make test` — Docker-free, stack-free and model-free.
One file per thing they guard; the mapping is the house's rule (a test file per subject), the spelling is Go's:

| Test file | What it guards |
| --- | --- |
| `checks_test.go` | The plugin's package check (`internal/packagecheck`, a shell script until work item 382) and the three POSIX-sh gates — `no-secrets.sh`, `checksums-check.sh`, `release-verify.sh` — each proved able to FAIL against a fixture tree built under `t.TempDir()`, plus a read-only pass over the real repository. It also holds `baseEnv`, the environment a fixture's git and scripts are run with: a home of its own, no configuration of the machine's, and one configuration file, written once by `TestMain` from `testutil.GitQuietConfig`, that turns git's own maintenance off. A commit, and the receiving end of a push, otherwise end by starting a `git maintenance` that outlives the command and can still be repacking the fixture when the test removes it (work item 424); it is a file because git takes `GIT_CONFIG_COUNT` out of the environment of a local push's receiving end. `TestAFixturesGitStartsNothingInTheBackground` reads from git's trace that a commit, a push and a fetch made with it start none. |
| `release_prep_test.go` | `release-prep.sh`: every refusal fires (dirty tree, wrong branch, a published tag, no changelog section, a red documentation gate, and beside a Muse package no catalog, a catalog that is not current, or a file git does not track); the dry run checks the catalog first, announces its write and leaves it alone. |
| `release_stored_test.go` | `release-stored.sh` (work item 746) in the release fixture, with a `gh` that hands out the release's files and a `cargo` that writes a directory: what is pushed and what the README then says, a second run, a release whose server did not change, a wrong checksum, a tree with other changes, a directory that the tests do not read, and the new kinds of record |
| `release_board_notes_test.go` | `release-board-notes.sh` (work item 745) with a stand-in `gh`, whose filters a real `jq` runs, and a stand-in `brigade`: the run waited for, red, missing, just out and long out, each line of releases, what is handed to the board and what it refuses; and that `release-notes.yml` names its runs and heads its files as the script reads them |
| `release_ci_check_test.go` | `release-ci-check.sh` (work item 399) against a stand-in `gh` that answers from a file: eighteen answers and overrides (green, red, cancelled, none, in progress then ended, a run that appears late, one that never ends, a `gh` that fails once and one that cannot ask at all, each override that fits and each that does not, a word for another commit among them), what it refuses before asking, the `--jq` filter run through a real `jq`, and seven mutations of the script, each caught by its case. |
| `release_guard_test.go` | `release-guard.sh` (work item 416) against the same stand-in `gh`: twenty-two answers (on and off `master`, green, red, no run, a run that does not end, each override in the tag's message that fits and each that does not, a tag with no message, two override lines, a tag that names another commit, GitHub not answering at each question), what it asks and in which repository, the filter that reads a tag's message run through a real `jq`, what it refuses before asking, and that `release.yml` runs it on the tag's commit and name in the job that every other waits on, with a token that may read the runs. |
| `release_prep_ci_test.go` | The release script obeys that check, run for real to its last step in fixtures whose `origin` is a bare repository: `release-prep.sh` stops with nothing changed on a red start, tags only after the release commit's run is green, stops over a red one with the commit pushed and no tag, and goes on from there on a second run, green or with the override, refuses a tag only origin has and a head origin does not have, and does not take the word for its start as a word for its release commit; `make` hands it the override, quoted; the message of the tag is its title alone, or carries the override as a line of its own (work item 416); and two mutations show that a script that tags past the check, or past a red build, is caught. |
| `release_one_test.go` | One release for the plugin and the server (work item 740, ADR 0110): `release-build-check.sh` in ten answers of a stand-in `gh`, and `release-prep.sh` tags nothing that was not built; `release-sides.sh` in eleven states of the two sides; `release-version.sh` with each of thirteen files at another version; `release-files.sh` with a file missing, too many, empty or changed; and the shape of the two workflows: no job of the build writes or pushes, `publish` alone can write and waits for all of it, in an order that a stop leaves little behind. |
| `release_pin_test.go` | `release-pin.sh` (work items 424 and 543), run for real in the release fixture with a bare `origin`, the stand-in `gh`, a `make` whose `push` commits and pushes and a `go` that writes the commit into the three files: a published release gets one commit on `master` that names its commit in the three files, and the same command again says so and asks nothing; a draft is waited for; a `release.yml` that failed and a release never published stop with nothing moved; a `gh` that cannot ask is asked again and stops after five times in a row; a change that came into the tree during the wait is not swept into the commit; a pre-release moves nothing; a run that stopped with the files written, or with the commit made and not pushed, is finished by the next; nine refusals come before `gh` is asked, an older release than the one `master` pins among them; and `release-prep.sh` runs the step after its tag, leaves the tag's message alone, says what to run when the step stops, says of a pre-release that nothing moves, and names the step in a dry run. |
| `packages_pin_test.go` | The pin of the Claude Code, Codex CLI and Grok Build packages against git (work items 424 and 543; `internal/packagecheck/pin.go`, whose own tests hold the three files' form and the writer): in a fixture with release tags, annotated and not, the Codex CLI check passes and names the release the pin is at, says `behind:` and passes when a newer release is tagged, and refuses a commit that is no release's, a release without Grok Build's package, files that name two commits and the package's directory on the default branch; with no release tag, or without the tag of the release `plugin/bin/VERSION` pins, it holds the form alone; a pre-release is never what the packages are behind; and a commit that breaks the rules is refused with both files as they were. |
| `announce_release_test.go` | `announce-release.sh`: what a release opens and closes against a `gh` that answers the listing from a file and records every write — the earlier announcements closed and nothing else (a work order, a person's issue, a title that names a version in passing, a pull request), an older tag's dispatch that leaves the newest open and opens none beside it, a release candidate's announcement closed by its release, versions compared as numbers, the issues read again after the opening, `plan` that writes nothing, and a listing or a close that fails; and that `release-notes.yml`'s step runs the script. |
| `send_release_notes_test.go` | `send-release-notes.sh`: the window and the adoption of an earlier run's draft against a fake GitHub API, the list of recipients and the footer, that no address is printed outside a mask line and that the token stays off argv, and a join of the send step's name and the secrets to `send-release-notes.yml`. |
| `keepalive_test.go` | `keepalive.sh`: the four rungs against a fake endpoint, and a join of its endpoints to `gotrue.go`, `postgrest.go` and the schema migration. |
| `gateway_install_test.go` | `scripts/gateway-install.sh`'s Resend inbox step (card 175): the real script run to its end against one fake playing Resend, the Management API and the project. A fresh team's first run reads the new inbox back by its id and completes, and so does one whose create answer carries no id (the list settles it); a refused create, a create answer that is not JSON and an inbox without a receiving address (just created, or already there, which is never created again) each stop saying what was checked, on one line with Resend's reason, with nothing done after; the card's second run, a re-run of an installed gateway and a dry run create nothing; no credential in the output or on argv. |
| `manifests_test.go` | `plugin/.claude-plugin/plugin.json`, `plugin/hooks/hooks.json` and `.claude-plugin/marketplace.json` parsed as JSON — the plugin's package check is textual by design and `claude plugin validate` never runs in CI. |
| `proof_test.go` | `proof.sh`'s delimited constants block, joined against the Go and SQL sources. |
| `proof_headless_test.go` | `proof-headless.sh judge`, over `testdata/proof-headless/`. |
| `proof_idle_wake_test.go` | `proof-idle-wake.sh wake`, over `testdata/proof-idle-wake/`, plus the frame literals it shares with `proof.sh`. |
| `proof_crash_resume_test.go` | `proof-crash-resume.sh catchup`, over `testdata/proof-crash-resume/`, plus the shared frame literals and the lease and liveness budgets. |
| `fixtures_test.go` | The ignore rules around the fixture trees, and that no compiled Python is tracked. |
| `muse_plugin_check_test.go` | The Muse Code package check (card 88; `internal/packagecheck`): the Muse Code package's allowlist, native manifest, one wrapper per hook and assets equal to `plugin/bin`'s, a package file git does not track (card 114), and (card 115) the marketplace catalog's shape and version, each proved able to fail. |
| `muse_digest_test.go` | The Muse catalog's digest (cards 115, 114): the committed `marketplace.json` is what `make muse-digest` writes, the package digest of `muse/brigade/` and its version (`internal/musedigest`, whose own tests pin the digests Muse reported); the Makefile, `release-prep.sh` and `release-build.yml` still write and verify it and never ask for Muse; and where `muse` is on PATH, Muse installs the package from the catalog in a throwaway root. |
| `skill_description_test.go` | The description limit of work item 306 (ADR 0025): each of the four package checks passes a skill whose description is 1,024 characters as a loader reads it, written as a folded scalar, and fails one of 1,025, naming the file and the length |
| `codex_plugin_check_test.go` | The Codex CLI package check (card 107; `internal/packagecheck`): the Codex CLI package's allowlist, native manifest, the three exact hook commands, the marketplace file and assets equal to `plugin/bin`'s, each proved able to fail; the manifest, `hooks/hooks.json` and `.agents/plugins/marketplace.json` parsed as JSON. |
| `setup_docs_test.go` | The setup copies join: the invocation forms of create, join, leave and reset must read the same in both setup skills and the member's and admin's pages (`docs/team-admin/create/create-the-team.md`, `docs/team-member/join/muse-code.md`, `docs/team-member/join/codex.md`, `docs/team-member/leave/leave-the-team.md`). |
| `docs_check_test.go` | The documentation gate of card 110 (`internal/docscheck`, `make docs-check`): green on the repository, and every rule proved able to fail against a copy of the tree with one violation planted — the README shape, a three-sentence persona section, a missing `Details:` line, an orphan leaf, a broken link and anchor, an unreachable page, an unindexed experiment, a harness without its pages, an unregistered package, an unlisted skill, an unimported rule file, an undocumented option, a stale make-target page, a stale command page, a command named on no page (card 112), a pinned version with no changelog section, and for the ADRs (work item 309): a bad name, a reused number, a title line of another number, a Proposed or missing Status, a superseding ADR that does not exist, no Decision section, one missing from the index, one the index links outside its list, an index with no list section, a misspelt Corrected entry, one outside the header, no index. The copy is never a repository: a worktree's `.git` file is left out. |
| `docs_decisions_test.go` | The half of the gate's `decisions` check that reads git (ADR 0001, work item 309), against a copy of the tree that is a repository with a planted ADR committed, git run with the from-scratch `baseEnv`. `TestDocsGateHoldsACommittedADR`: with no remote branch what is committed has landed; a Status line, a fact corrected under a Corrected entry and a repointed link (plain, titled, by reference) are allowed, and every other edit, a removal, a rename and a second change with no entry of its own are refused. `TestDocsGateHoldsWhatLanded`: with a remote default branch, an ADR a branch added may be revised commit after commit, a landed one is held even once the edit or the removal is committed, and putting the landed text back passes. `TestDocsGateLetsANumberClashBeRepaired`: of two ADRs landed under one number, one may take a number of its own with nothing else changed, and no other rename passes. `TestDocsGateTakesAnADRsOwnWords`: a fenced example and a sentence that starts with "Corrected" are no fault. `TestDocsGateSkipsHistoryInAPlainTree`: no `.git`, no history half. `ci.yml`'s `fast` job skips the file (`BRIGADE_DOCS_HISTORY_ELSEWHERE`, `historyElsewhere`) and `docs-history.yml` runs it (work item 556, ADR 0044); every other `make test` runs it. |
| `docs_history_test.go` | The move of `docs_decisions_test.go` out of `fast` (work item 556, ADR 0044), read from the sources: `docs-history.yml`'s `-run` pattern takes in every test of that file and no test of another file of this package, each of the file's tests calls `historyElsewhere` first, the workflow keeps its schedule, its dispatch and the push paths of the check, of `internal/adapterkit` and of the file, `fast`'s `make build test` step is the one line of `ci.yml` that sets `BRIGADE_DOCS_HISTORY_ELSEWHERE`, and neither the Makefile, another workflow, a script under `scripts/` nor an agent's brief under `.claude/agents/` names it. Each of eight was broken once by hand and the test named it; `fast`'s `env` as a block mapping passes. |
| `agent_token_test.go` | The token an agent holds (work item 438, ADR 0033): every workflow read, comment lines apart. Each step that uses `claude-code-action` is pinned by one full commit SHA, the same in every workflow, and is handed the job's own token in a job that grants `contents: read`, nothing at write and no `id-token` and never names `GH_ACTIONS_TOKEN`; or its job is one of the two a table names with its reason, the reviewer's and the fixer's, which then has that one agent step, grants the identity, hands no token, carries exactly the `additional_permissions` the table has (the reviewer's `contents: read` and `issues: read`; the fixer's `actions: read` and, since work item 450 and ADRs 0049 and 0050, `contents: read`) and grants its own token exactly what the table has (the reviewer's `contents: read`, which is what its git presents). No other job grants `id-token`, in a block, in the inline form or by `write-all`, and no workflow grants it to all its jobs. Shown failing on twenty-eight mutated copies. |
| `denied_tools_test.go` | The step of `claude.yml` that names the tools a fixer's session was denied (work item 450, ADR 0049): its script, read from the workflow, run as GitHub runs a step against made-up execution files whose inputs carry a marker. It prints the count and at most 20 names, each cut to a tool name's characters and to 80 of them, and never an input; it says so and exits 0 with no file, a file that is not JSON or a session with no denial; the step holds no token or secret, uploads nothing, runs when the agent step failed and cannot fail the job. |
| `loop_login_test.go` | The reviewer agent's login in the workflows (work item 397): every workflow read, comment lines apart; a login is compared whole and on one line with `claude[bot]`; `auto-merge.yml`, `claude.yml` and `review-pull-request.yml` carry the `==` and `!=` comparisons its table names (1, 4 and 7, 1), so none is dropped or turned round quietly; and any other read of a login or of the actor, however spelled (`.login`, `['login']`, `github.actor`, `GITHUB_ACTOR`), is a line its second table names, today the registry login of `release.yml`. Fifteen mutations, the removed prefix forms among them. |
| `auto_merge_test.go` | `auto-merge.sh` (work item 574, ADR 0052), run for real against a stand-in `gh` that answers through a real `jq` on recorded answers: the merge is asked for only at the approved commit with `--match-head-commit`, and only once every required check on that commit passed; a failed, cancelled or timed-out check, a head that moved before or during the wait, a base with no required check and a wait that ran out merge nothing. Also the lines of `auto-merge.yml` (the label compared whole, the default branch's script, no `--auto`) and of `review-pull-request.yml` (the guard read from the base commit). |
| `loop_work_order_test.go` | What an agent's checkout holds, and the lines of `claude.yml` a pull request's agent needs (work item 398, in the form work item 433 left). `agent-leftover.sh` run for real in eleven fixture checkouts: an untouched one, a build's ignored output, an edited page, a new file, a commit pushed and one never pushed, a commit on a branch no longer checked out, a stash, a name that is not plain, more than twenty paths, a `make` still running; eight mutations of the script, each caught by its case; and the four counts it writes for the scheduled jobs' gate. And the lines of `claude.yml`: `queue: max`, the pull request clause that matches the `claude` label's own event, a comment clause that takes a comment on a pull request only, the three `env` values, and nothing that an issue could start (no `issues` trigger, no clause on that event, no `open-pr`), with eight mutations. |
| `scheduled_job_test.go` | The scheduled jobs (work item 433, ADR 0032). Every verb of `scheduled-job.sh` run for real, 49 cases in fixture repositories with an origin beside them, a `make` that answers as told and a `gh` that answers from files and records its calls: the gate (nothing to change, uncommitted work, a stash, a commit on another branch, a rewritten history, a release pin held by the starting commit's guard, a workflow file, a failing target, a review left by an earlier session), the verdict (no review, a first line that is neither word and a refusal that carries the word are no approval, a reviewer that changed the checkout fails the job), the decision in eleven endings, the look for a token (a held value whole, a token's shape, in every file under the job's directory, never printed), the bundle and the landing (the commits become `scheduled/<job>-<date>`, nothing of the bundle is checked out, the landing job's own guard, paths, ancestry and look for a token), the pull request (title under the standing work item, the report as body, the merge armed only for a `when-green` job, for the commit the run pushed, and never made past red checks) and the sweep; a run on a branch other than `master` is refused by `sweep`, `land` and `open`. Thirty-four mutations of the script, each caught by its case. And the three workflows: one text from the marked line on, each job's own number, title, gate and merge above it, a schedule for the two that run each month and none for the repository review (ADR 0152), `contents: read` and `github_token` on all four agent steps of `work`, the edit tools named for the writer and the fixer and denied to the two reviewers, no `id-token` and no `GH_ACTIONS_TOKEN` there, the script read from the starting commit, nothing leaving before the look for a token, no agent in `sweep` and `land`, and the reviewer's skip of `scheduled/`; twenty mutations. `TestNothingNamesFifteenAsAWorkItem`: no workflow, agent file or rule file names `15` as a work item's number. |
| `supabase_start_test.go` | `supabase-start.sh` (work item 437), run for real around a stand-in that fails the way Docker did on the runner, with the lines of run 45383370769, and with stand-ins for `uname`, `sysctl`, `sudo`, `ss` and `sleep`, so no kernel setting is touched and no test waits. `start`: thirteen cases (the stack starts at once; the database's port is held once, twice and at every attempt; the API's port is held; a failure that is not a port's, alone and after a refusal; the words `address already in use` about what is no port of the stack; one attempt allowed; another wait; what is held before the first attempt; an `ss` that does not answer), each holding the exit status, how often the command ran, its arguments whole, the waits, the annotations and the line of the refused port's holder; the waits between the first and the last attempt are over 65 seconds. `reserve`: every port of `supabase/config.toml` written as root, what was reserved before kept, a refusal a warning, nothing read or written off Linux. Seventeen mutations of the script, each caught by its case. And `ci.yml`: both stack jobs reserve after the checkout and before `setup-go`, start through the script, and nothing starts the stack past it. |
| `shell_test.go` | Every `scripts/*.sh`, `scripts/ci/*.sh` and `plugin/bin/brigade`: no comment line may sit directly after a line ending in a backslash. A commit put four such comments inside the `exec env … \` that launches every nested `claude` session, and three proof scripts silently ran `env` instead while `sh -n`, both shellcheck versions and every other drift test stayed green. |
| `push_chain_test.go` | The chain of `make push` (work item 423): `make commit` runs typecheck, pull, lint, build and test, in that order, before its recipe stages anything; `make push` is `make commit` and the push; no step of the chain, nor a target one depends on, stages, commits or pushes in its recipe (what a script a recipe starts does is not read); the two targets' recipes are `scripts/commit-push.sh`'s `commit` and `push` steps and nothing else, and that script is run for real in a throwaway repository with a bare origin beside it (work item 443): a change is committed, an untracked file with it, and pushed; a merge concluded on a clean tree is pushed with nothing to commit and no message; with nothing to commit and nothing ahead both steps say so and end well, and git is asked to push nothing; and changes with no message are refused before anything is staged; and each place that says the chain in words (the Makefile's help line and the generated make-target page, `conventions.md`, the developer's pages on the gate, on committing and on a release, the `/commit` skill, `ci.yml`'s header and `release-prep.sh`) names those five steps and no other, in that order. |
| `backend_settings_test.go` | `scripts/backend-settings.sh` (P5-1), the step `make backend-install` runs after `db push`, run for real against a stand-in Management API that records every request, on a PATH whose `curl` records its arguments: a project already at its target gets no PATCH, a wrong field gets exactly one PATCH carrying that field, the two forbidden fields (`rate_limit_anonymous_users`, `site_url`) are never sent, and the personal access token is never an argument to curl. Every case runs against mutated copies of the script as well, where silence is the failure; the Makefile's recipe and shellcheck are held too. |
| `grok_bootstrap_test.go` | The bootstrap `plugin/bin/brigade` in a Grok Build session: with `GROK_SESSION_ID` set it finds its binary under `HOME` alone and starts it with `XDG_*`, `BRIGADE_PROFILE` and `BRIGADE_RELEASE_BASE_URL` stripped, and under an older host's marker (`CLAUDE_PID`, `MUSE_SESSION_ID`, `CODEX_THREAD_ID`) it keeps them; and `hook stop` with no binary cached downloads nothing. |
| `grok_plugin_check_test.go` | The Grok Build package check on its source (card 120; `internal/packagecheck`): green on the repository, and eight kinds of drift each refused (a skill missing or unreachable, an extra file, a symlink, a hook for the wrong host, a wrong catalog, a long end timeout, an MCP manifest). |
| `antigravity_plugin_check_test.go` | The Antigravity CLI package check (work item 532; `internal/packagecheck`): green on the repository, and eleven kinds of drift each refused (a skill missing or unreachable, an extra file, a symlink, a hook for the wrong host, a hook outside the package, a hook without `exec`, a fourth hook, a long timeout, an MCP manifest, a bootstrap that differs from `plugin/bin`'s). It also runs the bootstrap: it reads `HOME` and ignores inherited `BRIGADE_*` and `XDG_*`, before the binary is cached, the prompt and stop hooks print `{}` and exit 0; and a hook whose argv names `--host antigravity` and that fails before the binary runs does the same. |
| `package_check_test.go` | The one check of the five packages (work item 382; `internal/packagecheck`): every harness of `docs/harnesses.json` has rules under its id and no rules are left for one it does not list; Grok Build's check takes `--source` and no other argument; and three refusals the shell scripts made by the way they read a file are kept (a pin whose line ends the Windows way, a skill's name with an underscore, every `exec … hook <sub>` line of a Muse Code wrapper). It also carries the helper the other package tests run the check with, and the switch that skips a check on the real repository where `ci.yml`'s `fast` job runs it as a step of its own. |
| `release_notes_lint_test.go` | `release-notes-lint.sh` on fixtures, each refusal with a passing control beside it: notes that name a skill, a command or an asset that does not exist, that miss the version or a shipped asset, or that carry a placeholder, "Unreleased" or anything secret-shaped; the `email` kind and its renderer; the changelog section's "who must act" lines held word for word (work item 418); and `release-notes.yml` saying the notes' order once for its four prompts. |
| `move_docs_test.go` | What the manifest, the pages and the four packages' `move` skills say of a team's move, held against what the command does (work item 341): only sentences that were false once are pinned, such as that only a team's creator can move it. |
| `webhook_flags_test.go` | The flag table of `docs/project-owner/configure/webhook-gateway.md` (card 147): every flag `brigade-webhook-gateway --help` prints is a row of the table, and every flag the table names exists. The gateway is a second operator binary with no generator, so this test is what keeps its hand-written table honest. |

Those joins are load-bearing and are the reason no script here can become a `make` recipe body: a recipe can be
neither opened by a test nor shellchecked as a file.

## Fixtures

Three fixture trees live under `scripts/ci/testdata/`, one per proof script, named after the script it belongs to
(`testdata/proof-<name>/` ↔ `scripts/proof-<name>.sh`). Every case directory is lowercase-hyphenated and
topic-first, and **a case-directory name is the fixture's identity**: it is the key in the matching test's
mutation table, the tree root is pinned by a Go constant in that test, and `.gitignore`'s
`!scripts/ci/testdata/**/*.log` negation is keyed to the path. Renaming one is a defect, not a tidy-up.

Counts and per-case members, measured 2026-09-05:

| Tree | Cases | Files | Every case contains |
| --- | --- | --- | --- |
| `testdata/proof-headless/` | 15 | 121 | `stream.jsonl`, `transcript.jsonl`, `send.json`, `meta.json`, `map.json`, `decoys.before.sha256`, `decoys.after.sha256`, `expect.json` |
| `testdata/proof-idle-wake/` | 17 | 86 | `stream.jsonl`, `transcript.jsonl`, `meta.json`, `stdin-writes.log`, `expect.json` |
| `testdata/proof-crash-resume/` | 21 | 315 | `expect.json`, `meta.json`, `precrash/{stream.jsonl,transcript.jsonl,map.json,stdin-writes.log,watcher.log}`, `resumed/{the same five}`, `sessions/{pre-kill.json,post-resume.json}`, `inbox/after-catchup.json` |

Two cases carry one extra file each — a scorer output that was committed with the case: `proof-headless/api-refused`
has a `verdict.json` and `proof-idle-wake/woke-boundary` has a `wake.json`. Neither is read: each test copies the
case into a fresh `t.TempDir()` and the scorer writes its own, so the committed copies only make the file counts
above 121 and 86 rather than 120 and 85.

### To add a case

The same three steps for every tree; write the fixture from a real run's evidence, never from memory.

1. **Create `scripts/ci/testdata/proof-<name>/<case>/`** with exactly the member list above, and give it a
   lowercase-hyphenated, topic-first name that says what class it stands for. Every `expect.json` must declare
   the fields that define its class — for `proof-crash-resume` at least `verdict`, `exactly_once`,
   `delivered_count`, `resumed` and `because`, and for `proof-idle-wake` a non-empty `because` — because a
   fixture that pins nothing would "pass" while asserting nothing.
2. **Nothing else is needed for the case to be exercised.** Each test enumerates the tree with `os.ReadDir` and
   subtests every directory it finds against that directory's own `expect.json`, so a new case runs the moment
   it exists. Each test also asserts a *minimum* case count (15 for headless, 13 for idle-wake, 15 for
   crash-resume), so deleting cases fails; adding them never does.
3. **Add a row to the mutation table in the matching `*_test.go`** (`proofHeadlessMutations`,
   `proofIdleWakeMutations`, `proofCrashResumeMutations`) if the case introduces a class the table does not
   already bite on. A mutation makes ONE change to a clean fixture — a dropped line, an edited JSON key, an
   injected tool call — and requires the verdict to flip; the helpers fail loudly when their anchor is missing,
   so a mutation can never silently apply to nothing.

Then, if the case was cut from a real run, run `make test` and confirm `TestFixturesAreNotGitignored` still
passes. It is the guard for the failure that produced it: the P4-3 commit carried seventeen `stdin-writes.log`
fixtures that `.gitignore`'s bare `*.log` swallowed at `git add` time, so every local run passed against the
files on disk while CI failed on a clean checkout that never had them (run `33915532579`).

### Grok monitor package (card 120)

`make grok-plugin-check` is strict: native manifest/catalog, four exact exec hook commands, fifteen reachable
skills, no symlinks/stray files and all three bin assets equal to `plugin/bin`. Mutation tests exercise source
checks; `--source` is a diagnostic subset and never CI/release readiness. Canonical VERSION/checksum copies
are existing release-produced assets; only the normal release sequence changes their contents. The package's
[monitor contract](../../grok/brigade/README.md) separates local-injection ACK from native/model receipt.
