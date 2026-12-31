# Build and test

## If you want to

| If you want to | Go to |
| --- | --- |
| run what a push and a release must pass | [Run the gate](#run-the-gate) |
| run the tests, the live suites, the Syncthing tests, the conformance suite | [Run the tests](#run-the-tests) |
| run the proof scripts against real sessions | [Run the proofs](#run-the-proofs) |
| know what each CI job and script does | [Know the CI](#know-the-ci) |
| try what is on `master` on a running server | [Use the development server](#use-the-development-server) |
| show the Trello sync to somebody | [Show the Trello sync](#show-the-trello-sync) |
| see every make target with its help line | [See every make target](#see-every-make-target) |
| see every brigade command with its usage and flags | [See every brigade command](#see-every-brigade-command) |

## Run the gate

1. `make typecheck lint build test vuln deps-check schema-check tidy-check docs-check`.
2. `make push` runs typecheck, pull, lint, build and test before it commits; CI's `fast` job runs the rest.

Details: [Run the gate](gates.md).

## Run the tests

1. `make test`: unit, testscript, harness, conformance(fs), conformance(rest), with `-race`; no Docker, no stack.
2. `make supabase-start supabase-env`, then `make test-all`, before touching `supabase/`.
3. `BRIGADE_TEST_SYNCTHING=1 go test -run TestRealSyncthingIntegration ./internal/syncadapters/syncthing` for the real daemon.
4. `make server-check server-test` for `server/`, the Rust workspace, which `make test` never runs.

Details: [Run the tests](tests.md).

## Run the proofs

1. `make e2e`: the no-LLM proof in watcher sink mode against the local stack (CI runs it).
2. `make proof`: adds the live proof, a message that wakes an idle Claude Code session (needs a logged-in
   `claude` and `tmux`). Run it before a release; no CI job can.

Details: [Run the proofs](proofs.md).

## Know the CI

1. `ci.yml`: `fast`, `lint`, `windows`, `supabase`, `e2e` and `server`, side by side, then `deploy-staging`; `release.yml` on a `v*` tag.
2. [scripts/ci/README.md](../../../scripts/ci/README.md) says what every script does and what calls it.

Details: [Know the CI](ci.md).

## Use the development server

1. `curl https://development-brigade.appshapes.com/build` says which commit of `master` runs there. It follows by itself
   when `ci.yml` is green.
2. Made-up teams alone: everything on it may be deleted at any time.

Details: [The development server](development-server.md).

## Show the Trello sync

1. `go run ./cmd/brigade-trello-demo --board <its short id> --key-file <file> --token-file <file>` puts the made-up board at Trello back as the story begins.
2. A new team on the development server, with nothing on its board, brings it in front of whoever watches.

Details: [Show the Trello sync](trello-demo.md).

## See every make target

1. `make help`, or the generated page.

Details: [make targets](../reference/make-targets.md).

## See every brigade command

1. `brigade help --all`, or the generated page; `make docs-generate` rewrites it from `internal/cli`'s table.

Details: [brigade commands](../reference/commands.md).
