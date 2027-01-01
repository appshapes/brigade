# Run the tests

```sh
make test                                  # unit + testscript + harness + conformance(fs) + conformance(rest), -race, coverage profile
make supabase-start supabase-env && make test-all   # + pgTAP, advisor lints, integration, conformance(supabase), e2e
```

`make test` is Docker-free and stack-free. The live Supabase tests are opt-in behind `BRIGADE_TEST_LIVE=1`, which
`make test-integration-adapter` and `make test-integration-gateway` set: `make test-integration` runs both, then
`make test-integration-functions` (the mail and Slack gateways' inbound Edge Functions, run by Deno against the
stack's database, `supabase/functions/_live/`) and `make test-integration-conformance` (CI's `supabase` job
runs the first three, its `e2e` job the last); `make
test-db` runs the pgTAP tests in
`supabase/tests`; `make advisor-lints` mirrors Supabase's Security Advisor lints with the database container's
`psql`.

A local stack left running for more than three days has no partition of `realtime.messages` for today, because
Realtime makes them from yesterday to three days ahead when it starts (what its janitor does later on a local stack
is not established), and Realtime then refuses every private channel's join. So the adapter's live tests restart
Realtime once for it before the first test, where `BRIGADE_TEST_DOCKER=1` gives them docker (work item 448).

## The real Syncthing

The Syncthing adapter's tests use a fake REST server and a fake `syncthing` script launched as `/bin/sh <script>`.
Two tests run the real daemon on `PATH` and are skipped unless `BRIGADE_TEST_SYNCTHING=1`, so `make test` starts no
daemon and opens no port:

```sh
BRIGADE_TEST_SYNCTHING=1 go test -run TestRealSyncthingIntegration ./internal/syncadapters/syncthing
BRIGADE_TEST_SYNCTHING=1 go test -count=1 -timeout 15m -run TestTwoSessionsSyncAFolderThroughSyncthing ./internal/harness/e2e/ -v
```

The second is the two-session smoke: two personas, two instances, a file each way, a conflict, the stop with the
last session; a few minutes.

That smoke and the board's (`TestABoardSpansTheTeamsRepositories`) each have a twin on a team on a Brigade server,
where both sessions attach through the bundled `rest` adapter and the two instances find each other from the
roster the server answers. They run against the stand-in server, or against a built `brigade-server` when
`BRIGADE_E2E_SERVER` names one (`make server-test` leaves it at `server/target/debug/brigade-server`):

```sh
BRIGADE_TEST_SYNCTHING=1 BRIGADE_E2E_SERVER=$PWD/server/target/debug/brigade-server go test -count=1 -timeout 15m \
  -run 'TestTwoSessionsOfATeamOnAServerSyncAFolder|TestABoardSpansTheRepositoriesOfATeamOnAServer' ./internal/harness/e2e/ -v
```

## The conformance suite

`brigade-conformance` is the arbiter for an adapter: 61 cases, three principals in two teams, an environment built
from scratch. `make test` runs it against the fs adapter and, through `bin/brigade-rest-stub` (a stand-in server
for [the backend REST contract](../../backend-rest-v1.md) that runs the fs adapter in-process), against the
bundled `rest` adapter. The three team administration cases (C-48 to C-50) run in the second: the fs adapter does
not advertise `team.admin`, so they are skipped in the first. The two cases of a team's move (C-51 and C-52) run in
both, against the Supabase adapter and, in `make server-test`, against the built server: from plugin 0.57.0 and
server 0.8.0 the `rest` adapter advertises `team.move` too, because a server keeps the record of where a team went
(work item 341, ADR 0010), and the server's own test names the two cases so that a run which skipped them would
fail. The three cases of the backend a team goes to (C-53 to C-55: `team
take-in`, `team open-move` and `team close-move`) run in the second and in `make server-test`, against the stand-in
and against the built server: only the `rest` adapter advertises `team.take_in`. The two cases of the team's board
(C-56 and C-57: `board push`, `board changes` and a watch that follows the board) run in the same two, for the same
reason: only the `rest` adapter advertises `board.exchange`. The move itself, a member's session following its team with no
command run, is proven end to end from the fs adapter in `make server-test`, and from the local Supabase stack by
`make test-move-live`, which needs the stack and a Rust toolchain together and so is run by a developer and by no
CI job. The move by one command, `brigade team move --to` (work item 328), is proven the same way in
`internal/harness/e2e/rest_move_test.go`, `rest_move_sessions_test.go` and `rest_move_checks_test.go`: from the
fs adapter to the stand-in server in `make test` and to the built server in `make server-test` (the move and what
stops it, the command stopped at each step and run again, the move made from inside a session, a take-in whose
answer is lost and the same command run again, the sessions that are running when the command is run from one of
them, a record that exists and is not cleared, the command killed in the middle of a step, a finished move run
again and stopped, a server that asks for a creation token, and a member who did not create the team), and from
the local Supabase stack in `make test-move-live`. A team's move from one server to another (work item 341) is in
`internal/harness/e2e/rest_server_move_test.go`, between two stand-in servers in `make test` and two built servers
over TLS in `make server-test`: the move by its owner with a member's next session following at its start, the
sessions that are running following at their next prompts, a team that comes back to a server it left, a member
who missed a move, and, with the built server only, a destination that is a copy of the old server's data. `make conformance adapter=<executable> [args="-- fixed args"]` runs it against any adapter, with `--shared-env <VAR>` when every principal must share a directory and
`--setup <cmd>` when principals are provisioned out of band ([Write an adapter](../change/adapters.md)). `make test` and
`make server-test` give a watch a minute for what the protocol wants within seconds (`--limits-at-least`), so that a busy
machine turns nothing red; CI holds the adapters to the protocol's own limits (ADR 0142). Its own
positive control is four deliberately broken builds of the reference adapter, each of which must fail exactly its
own cases.

## The server

```sh
make server-check        # rustfmt and clippy on server/, warnings denied
make server-test         # cargo test, then the conformance suite against a running brigade-server
```

`server/` is a Rust workspace outside `make test` ([Change the server](../change/server.md)). `make server-test`
builds the Go binaries, runs the workspace's tests, and then runs `brigade-conformance` through `bin/brigade`'s
`rest` adapter against a server it starts: on the file log, and with `--slow` on the Cavalry feed. One more
test there drives the built adapter against the built server through a front that loses an answer: a `team
take-in` whose answer never arrives, run again, owns the team. It ends with 1,500 random boards that the Go and the
Rust copy of the board's rules must read alike ([The board's rules](../change/server.md#the-boards-rules)). It needs
`cargo`, Linux or macOS, and room in the temporary directory, where the tests put Cavalry's driver directory:
21 MiB for each test on the feed that runs at a time, and 201 MiB for the one that reads back what the released
0.9.0 recorded.

## A server and a plugin of different versions

A customer's server is not updated on the day its members' plugins are. CI's `server` job runs this commit against the last
release both ways, and against the oldest server that is promised to work, after `make server-test`, and each step names the two versions it ran:

```sh
make versions-apart-plugin   # this tree's plugin on the last released server
make versions-apart-oldest   # this tree's plugin on the oldest server that is promised to work, 0.11.1
make versions-apart-server   # the last released plugin, by its own tests, on this tree's server
```

They ask GitHub for the release, so they need `gh` and the network, and take about a minute each. When you write an
end-to-end test of something that an older server lacks, begin it with `needsServer(t, "<the first version that has it>")`. A red
`versions-apart-server` is never mended that way: it says that an operator who updates breaks members who have not.

`versions-apart-plugin` also starts the last released server on what this tree's server left, because an operator may go back. Two lists say what
is new there, and each entry names the last release that does not have it: `NEW_IN_THE_STATE_AFTER` in `server/crates/brigade-server/tests/stored.rs`,
for a member of the state that such a server loses, and `NEW_AFTER` in `server/crates/brigade-core/tests/stored.rs`, for a kind of record. Add
the entry in the change that brings the thing. It ends by itself with the next release, so a cut takes nothing off.

## The drift tests in scripts/ci

`go test ./scripts/ci` runs the Go tests that prove each CI script can fail, against fixture trees: the plugin
check, the secret scan, the checksums check, the release verify, the keep-alive, the release-notes lint, the setup
copies join (`setup_docs_test.go`: the same commands in the skill and the member pages) and the documentation gate
(`docs_check_test.go`). They run in `make test`, so they bite before a push.
