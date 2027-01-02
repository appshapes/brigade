# Change the server

`server/` is the Brigade server: a backend for [the backend REST contract](../../backend-rest-v1.md) that keeps a
team on the file system and on a Cavalry feed, with no Supabase project (work item 89; the plan is
`.context/plans/brigade-server.md`). It runs one instance today. A team is created on it with `brigade team create
--adapter rest`, and its team file names the server's url and, for a certificate no authority signed, that
certificate's fingerprint. Its first release is 0.1.0; the operator's pages are [Project Owner ›
Server](../../project-owner/server/README.md).

## Three rules

1. **No shared code.** `server/` is a Rust workspace of its own. It touches the rest of the repository through the
   contract page and through the conformance suite run with the bundled `rest` adapter, and nothing else.
2. **Outside the acceptance gate.** `make test` and `make push` run no Rust. The server has its own targets and its
   own CI job, `server`, which the `master` ruleset requires since the first server release.
3. **Its own version and dependency list.** `server/VERSION` (a test holds `Cargo.toml` to it) and
   `server/deny.toml`, which names every crate the server links. A new crate is added there in the change that
   adds it. The HTTP and TLS stack is hyper, tokio and tokio-rustls on ring (owner ruling, 2026-11-12).

## The crates

| Crate | What |
| --- | --- |
| `brigade-core` | The rules, with no I/O and no clock. `answer` takes a request's path and body, checks it in the stand-in server's order, answers it against the `State` and makes its `Entry` of records; `State::replay` is what a restart and a standby run over the same entries. |
| `brigade-board` | The rules of the Brigade Board, a second time: what a team's change files add up to, and the change file of each act, as `internal/harness/workitem` has them ([ADR 0055](../../decisions/0055-write-the-boards-rules-in-rust-too-held-to-go-by-one-set-of-test-boards.md)). "The board's rules" below says how the two are held together. |
| `brigade-connect` | What the work of another tool becomes on the board, with no I/O: `trello.rs` reads what Trello answers, `arrive.rs` says what comes, where to, and what does not, and makes the board of it. "Another tool's board" below says more. |
| `brigade-log` | The ordered log behind one trait, `Log`: `append` returns after the sync, `read_from` plays the entries after a position, `release` says what the kept snapshots cover. `FileLog` is one file, for tests; `CavalryLog` (feature `cavalry`) is a recorded Cavalry publication. `Sealer` seals each entry with AES-256-GCM. Every sync of the server goes through `disk`, and clippy refuses one that does not: a debug build on macOS takes the plain `fsync` there ([ADR 0146](../../decisions/0146-wait-for-the-drive-in-what-ships-and-not-in-a-debug-build-on-macos.md)). |
| `brigade-gateway` | What the mail, Slack and Microsoft Teams gateways decide and what they write, with no I/O: the directives at the top of a text, which session an argument means, the Brigade body of a mail or a Slack message and the mail or the post of a session's message, the roster's text, the signature checks, and for Slack's Web API, Resend and Postmark the request to make and the reading of its answer. It is the Edge Functions' shared TypeScript ported text for text, and its tests are theirs. |
| `brigade-server` | The binary: the options, the one thread that owns the state and the log (`engine.rs`), snapshots, HTTP and TLS, under `app/` the board's app (its files, its sign-in and the folded boards it reads), and under `gateway/` the gateways' I/O: their configuration and state, the HTTPS client, the loop and the two endpoints. |
| `brigade-scratch` | `Scratch`: a test's own folder in the temporary folder, removed when the test ends, also when it fails. `start` and `starts_are_over`: a test starts a process with the first, and what opens a locked file again waits with the second, because a process that is being started holds a copy of each lock. For tests alone, under `dev-dependencies`; clippy refuses `std::env::temp_dir` everywhere else (`server/clippy.toml`). |

## Build, check and test

```sh
make server-build        # server/target/release/brigade-server
make server-check        # rustfmt, and clippy with warnings denied, with and without the Cavalry feed
make server-test         # the server's tests, the conformance suite against a running server, and a team on one
make server-deps-check   # cargo-deny against server/deny.toml; `cargo install cargo-deny --locked` once
```

The toolchain is the one `server/rust-toolchain.toml` pins; rustup installs it on the first `cargo` run inside
`server/`. Cavalry builds on Linux and macOS only, and cargo fetches it from GitHub at the pinned commit.

`make server-test` builds the Go binaries first, because the oracle is the conformance suite through
`bin/brigade`'s `rest` adapter (the contract's section 6). It runs the suite twice: on the file log, and with
`--slow` on the Cavalry feed. With it runs one test of the two built programs together that no suite can
make: `bin/brigade`'s `rest` adapter takes a team in through a front that loses the server's answer, and the
same command run again owns the team and opens its move
(`a_take_in_whose_answer_is_lost_is_run_again_by_the_built_adapter_and_owns_the_team`). Beside it, `crates/brigade-core/tests/rules.rs` holds the same rules at the size of a
function call with the clock in the test's hands, and `crates/brigade-server/tests/server.rs` holds what only a
process shows: a kill and a start, a receive that waits, TLS, a process held still past Cavalry's timeouts.
The tests in `crates/brigade-log/src/feed.rs` hold the feed's read back on its own, at a size the others do not
reach: a process that appends about 20 MiB of records, of one frame and of many, is killed, and the next start
reads back every record it had answered ("Cavalry" below says which kills).
And `server/testdata/stored/` holds what released servers left on the disk, a data directory for each release
from 0.9.0 on, which `crates/brigade-core/tests/stored.rs` and `crates/brigade-server/tests/stored.rs` read
("What stays true" below).

The member's side has one test of its own, `TestATeamOnAServerThroughTheRealBinary` in `internal/harness/e2e`: the
built `brigade` creates a team with `--adapter rest`, a second member joins from inside a session, both sessions
start, and a message one sends reaches the other's inbox. `make test` runs it against the stand-in server; `make
server-test` runs it against `brigade-server` over TLS, with a certificate made for no address, so that only its
fingerprint in the team file can make a member trust it.

### The board's rules

`brigade-board` answers as `internal/harness/workitem` does, and three things hold it there. A case is a board's
files, acts upon that board, and what Go makes of both; `internal/boardcases` has its shape.

- `internal/harness/workitem/testdata/boards` has a case for each rule. `make test` fails when an answer there is not
  what the Go rules give, and `cargo test -p brigade-board` when it is not what the Rust rules give.
- `make server-test` ends with 1,500 random cases and prints their seed.
- `internal/harness/workitem/testdata/unicode.json` has a hash for each fact of Unicode the rules lean on.

**To change a rule**: change the Go package, write a case for it (its `rule`, `files` and `acts`; no answers), run
`make board-cases`, read what the answers became, and change the crate until its tests pass.

**What an act writes and refuses** is held to the commands in the same way, in `testdata/acts.json`: made-up boards, the acts
of the app upon them, and the answers of the real `brigade work-item` and `brigade roadmap`
(`internal/harness/commands/workitem_acts_test.go`, and `brigade-board/tests/acts.rs` for the crate's `act.rs`). For a new rule, write
a case with no answer; `make board-cases` writes the answers of these too
([ADR 0066](../../decisions/0066-judge-an-act-on-the-folded-board-and-take-it-only-if-the-board-still-stands.md)).

**When a random board differs**, print it with the seed and the number the failure names, cut it down to the rule
it shows, and commit it as a case:

```sh
go run ./cmd/brigade-board-cases random --seed <seed> --only <n>
```

**When the Go toolchain has another version of Unicode**, run `make board-cases`, which writes `tables.rs` too, and
pin `unicode-normalization` in `server/Cargo.toml` to the release with that version.

### The board's app

`server/app/` is the page that people open in a browser; [its README](../../../server/app/README.md) says what is where. The
server has the built files in its binary, so they are committed.

```sh
make server-app          # build it into server/app/built; commit what it writes with your change
make server-app-check    # the types, and server/app/built compared with what the sources make
make server-app-test     # its tests on a stand-in server, in three browsers with no window
make server-app-e2e      # the app on the built server: a link, a sign-in, a board that follows, a removal
make server-app-test-linux FILES=test/app.test.ts    # the tests with the letters that CI has; without FILES, all of them
```

The first four need Node 24 and Playwright's browsers (`npx playwright-core install` in `server/app`), and nothing else here does.
The last needs Docker alone. Run it before you push a change of how the app is laid out: the app takes each machine's own letters, and
those of CI's Linux are up to a fifth wider than a Mac's, so a page can fit on a Mac and turn CI red. For one test by its name, call
`scripts/app-test-linux.sh` with the test runner's own arguments.
`BROWSERS=chromium` opens that one alone, as CI does. A shape of an answer changes in `server/app/src/shapes.ts` and in
`examples/` first; `crates/brigade-board/tests/view.rs` holds the server to the examples.

## Run one

```sh
server/target/release/brigade-server --data /tmp/brigade-data
bin/brigade-conformance --env BRIGADE_REST_URL=http://127.0.0.1:8743 --adapter bin/brigade -- adapter rest
```

`brigade-server --help` lists the options. The data directory holds `lock` (one server per directory),
`record.key` (the key entries are sealed under, made on the first start, mode 0600), `snapshots/` and the log:
`feed/` for Cavalry, `log/` for `--log file`, and `boards/`
([The boards](#the-boards)). A directory that holds a log and no `record.key` has lost it, and
the server refuses it: a new key would open nothing that is there. A snapshot is written every
`--snapshot-every` entries, after a start that read entries and at a stop; the newest three are kept, and the
log is shortened only to the oldest of them, once two exist, so a damaged snapshot always has one behind it and
every entry since. A stop takes no new connection, answers what is being answered (a receive that waits at
once, the rest within five seconds) and then writes its snapshot. A stop is listened for before the server says
that it is up: the address file and the `listening on` line come after the SIGTERM and SIGINT streams are made,
so a stop at the first sight of either is a stop (work item 374; `a_stop_at_the_first_sight_of_the_address_is_heard`
in `tests/server.rs` holds it). Keep that order when the start changes. A stop that comes after the streams are
made and before the server is up ends the start where it stands, with `stopping: the stop came before the
server was up` and neither the file nor the line (`before_a_stop` in `main.rs`). Before the streams, while the
log is read, the signal ends the process at once: nothing listens yet and nothing has said that anything does.

The listener follows the owner's ruling of 2026-11-12. With `--tls-cert` and `--tls-key` the server serves HTTPS
itself, and its start line names the certificate's fingerprint (`certificate sha256:…`): what `team create
--certificate` takes and the team file pins, when no authority signed the certificate. With `--tls-self-signed`
the server makes that certificate itself on its first start (`tls.rs`, rcgen on ring), keeps it and its key in
`<data>/tls`, and serves the same one on every later start: a new certificate would be one no team file pins, so
a directory that holds one of the two files and not the other is refused, never repaired. Without them it serves plain HTTP, on a loopback address only, unless `--tls-in-front` says that TLS ends
in front of it; a start that would put plain HTTP on any other address is refused before the directory is touched.
What stands in front must pass the `Authorization` and `Brigade-Create-Token` headers, allow a body of 8 MiB, hold
a quiet request open for more than 30 seconds (the receive that waits) and never send a `POST` again by itself.

Anyone who can reach a server may create a team on it (owner ruling, 2026-11-12). An operator who wants otherwise
starts it with `--create-token-file`: creating a team then needs that file's token in the `Brigade-Create-Token`
header, and everything else is unchanged.

## Taking a team in

From 0.7.0 a team's move from a Supabase project is one command of its administrator's,
`brigade team move --to <url> --secret-file <path>`, whose three requests a running server answers
([Taking a team in and moving it by request](#taking-a-team-in-and-moving-it-by-request)). The operator's
commands of this section and of [Moving a team's members](#moving-a-teams-members) are the older way, and stay.

`--import-team <name> --join-secret-file <file>` writes one `team.created` record for a team that exists
elsewhere: the reference inside the secret, the name, the SHA-256 of the whole secret, and no creator and no
member. A join checks that hash against the team the secret names, so the team's members join with the secret
they have. It is a job of its own kind for the engine, appended and synced like any other, and not a request:
no path of `answer` reaches that kind. It runs between a stop and a start,
because one process owns the log. The same secret again changes nothing; another secret for the same reference
is refused.

## Administering a team

From 0.4.0 the contract's section 3a is three requests like any other: `/v1/team/rotate-secret`,
`/v1/team/revoke-member` and `/v1/team/transfer`. One gate in `execute.rs` answers them for an owner of the team and
gives everyone else exactly what `member_team` gives a stranger.

- **Four records.** `team.secret_rotated`, `member.revoked`, `members.revoked_by_version` and
  `team.owner_changed`. A revocation by version is one record however many members it covers, because an entry
  has a longest size: applying it finds the members from the state alone. Applying `member.joined` sets the
  member's `joined_secret_version` to the team's.
- **The owners** (ADR 0129, `brigade-core/src/owners.rs`). `Team.created_by` is the installation that made the team or was handed it, and `Team.owners` holds the persons who were made owners beside it, with since when, by whose word and what
  the others are told. Ask `is_owner`, `is_owner_installation` or `is_owner_person`, and never compare with `created_by`: an owner's other computers and what they sign in with have the place too. `created_by` is `-` where owners are left and none has a computer, so that a server from before does not give the team to whoever joins next.
  With `owners.stands_in` it names an owner's computer for that server alone, found anew whenever somebody comes, goes or is tied, and `Team::owner()` answers none.
  Three records change it: `team.owner_changed`, `team.owner_set` and, for what somebody has seen on Home, `team.owners_seen`. A team that the operator took in has none until a join whose request
  `may_own`: the HTTP listener passes true, and the gateways' join inside the server passes false. A team that
  was taken in by request has the caller that took it in.
- **`--set-owner <team_ref> --principal <principal_ref>`** is a job of its own kind between a stop and a start,
  as the import is, and no request reaches it. **`--take-back <team_ref> --secret-file <path>`** is another: one
  entry of a rotation, a revocation by version of everyone and an owner change to nobody, so that the first
  member to join with the new secret owns the team. The file's place is held before the entry is appended.
  **`--remove-team <team_ref>`**, from 0.9.0, is the third ([Removing a team](#removing-a-team)).
- **Snapshot format 2** came with them. A 0.3.0 passes a format 2 snapshot over and then refuses a log that
  holds a record it does not know, so it never reads a state whose bans it would drop.
- **A gateway reads its join secret file again** before each attempt to join, at most one a minute after a
  refusal, and presents the credential it holds, so it comes back as the member it was and a ban of it holds. A
  rotation followed by a revocation by version therefore needs the file replaced and nothing restarted.

## Moving a team's members

From 0.5.0 a team opens to a second secret for a time, the move ticket, so that a member's session follows a
team that was taken in with no command of the member's (work item 273; the plan's section 4.9). The contract
does not change: `/v1/team/join` carries a ticket as it carries the join secret, and no answer has a new
member. Recording the ticket on the backend the team leaves, and following it, are the plugin's.

- **`--open-move <team_ref> --ticket-file <path> [--ticket-days <days>]`** and **`--close-move <team_ref>`** are
  jobs of their own kind between a stop and a start, as the import is, and no request reaches those kinds. From
  0.7.0 the team's owner asks for the same by request (the next section). The
  ticket is minted as a join secret is, `brg1.<team_ref>.<random>`, for 1 to 365 days, 30 unless told
  otherwise. Its file's place is held before the entry is appended, by the writer `--take-back` uses, and the
  file is the one place the ticket is.
- **Two records.** `team.move_opened` holds the ticket's SHA-256 and its end, a whole second;
  `team.move_closed` names the team. A team has one move: applying `team.move_opened` puts the ticket in the
  place of the one the team had. `Team.move_ticket` stays after its end, admitting nobody, until a record
  takes it away: the end is a time, and no record marks it.
- **The join.** `team_join` holds what was presented against the hash of the join secret and the hash of the
  ticket, both every time. A ticket admits while the request's time is before its end. Its join never makes an
  owner, whatever `may_own` says, because every member of the team on the backend it leaves can read the
  ticket. Its `member.joined` carries `by_move_ticket`, which is written only when it is true and is read by
  the journal's line alone: the membership is the one the secret makes, under the team's current secret
  version.
- **A rotation closes a move.** `/v1/team/rotate-secret` and `--take-back` append `team.move_closed` after
  `team.secret_rotated`, in the same entry, when the team has a move. Neither answer changes.
- **Snapshots are format 3.** This build reads formats 1 to 3, and writes a team that is not moving as format
  2 wrote it. A 0.4.x passes a format 3 snapshot over and refuses a log that holds one of the two records, so
  it never reads a team whose move is open as a team with none. Where no move was ever opened it starts from
  the newest snapshot of its own that is kept, or from the log's first entry, and writes format 2 again.

## Taking a team in and moving it by request

From 0.7.0 the contract's section 3b is three requests like any other (work item 328, ADR 0006): a server that
runs takes a team in for the caller that presents its join secret, and opens and closes a move for the team's
owner. The operator's three commands stay as they are, and call the same functions.

- **`/v1/team/take-in`** is an open path, as a creation and a join are, and a creation path:
  `Command::creation_path` is what `answer` holds to `may_create`, once the body is known to be one JSON
  object and before any member of it is read. `wire.rs` holds the reference inside the secret to
  `limits::MAX_TAKEN_IN_TEAM_REF_CHARS`, because the caller chose it and the state keeps it. `team_take_in` in
  `execute.rs` has two branches. A team the state does not hold is taken in by one entry: the credential of a
  new principal, `team.created` with the reference inside the secret, the secret's hash and the caller as
  `created_by`, and `member.joined`. A team the state holds is handed to `team_join` as it stands, so every
  rule of a join holds without a second copy of it, and what `team_join` refuses for its secret is answered
  `conflict` with `other_join_secret`, the refusal of `import_team`.
- **`may_own` is read by a take-in too.** A caller whose request may not own takes a team in with no owner, as
  the operator does. Only a gateway's request may not, and no gateway takes a team in.
- **`retry_key`** is read last by `wire.rs`, into a `RetryKey` that prints as nothing of itself, and only its
  form is held there. `execute.rs` hashes it before it looks at the team. The hash goes on `member.joined`
  (`retry_key_hash`, written only when it is not empty) when the request made a principal and made it the
  team's owner, in either branch, and applying that record sets `Team.take_in_retry` to the hash and the
  principal, and `Principal.retry_key_in` to the team: the way back from a record that names the principal.
  The team's member is the one fact of a key and all a snapshot holds of one. The principal's is never
  written and never read: `State` is read through `Written`, which reads it off the teams
  (`find_the_ways_back`), so a snapshot of any build starts a server on which the owner's own record ends
  the key.
  `repeated_take_in` tells a take-in made again: no credential the state knows, the team's current secret
  and the kept hash. `join` then acts for that principal, and `reissue_credential` writes a
  `credential.revoked` for every credential that names it and one `credential.issued`, in the entry of the
  join, whose `member.joined` carries the hash again. Nothing in the answer of any other take-in differs by
  whether the team keeps a key.
- **The key ends in `State::apply`**, with the first record that its principal's own request makes. A record
  that names the principal as the one who acted ends the key that principal has: `session.opened`,
  `member.left`, a `member.joined` with no hash, and `credential.revoked`, which a take-in made again writes
  too, so that entry's join keeps the key once more. A record that only the team's owner is answered for ends
  the key the team keeps: `member.revoked`, `members.revoked_by_version`, and `team.move_opened` and
  `team.move_closed` when they say `by_owner`, which the owner's request writes and the operator's command
  does not. `team.owner_changed` to another principal and `team.secret_rotated` end it as well. So a team
  keeps a key for its owner alone, the same request after the end is a stranger's join, and nothing that
  leaves no record, a read or a refusal, ends anything. The five records of a session (`session.resumed`,
  `session.heartbeat`, `session.closed`, `message.accepted`, `message.acked`) have no arm, because none can
  be an owner's first: a principal that a team keeps a key for has no session, and the request that gives it
  one ends the key. A new request of the owner's that leaves a record of another kind
  needs its arm here. `rules.rs` holds that from both sides: one test asks every request the server reads
  with the credential of an owner whose key is kept, and does not build when a request is added that it does
  not name; and the walk of twenty thousand requests holds at every step that such an owner has no session
  and is in no other team, names every kind of record in a match that does not build when one is added, and
  starts again from a snapshot and the log after it every 199 steps.
- **`taken_in`** is one member more of `team.created`, written only when it is true and read by the journal's
  line alone, as `by_move_ticket` is on `member.joined`. The team is the team a creation makes, so there is no
  new kind of record and no new snapshot format: a 0.6.0 starts on what 0.7.0 wrote.
- **`/v1/team/open-move` and `/v1/team/close-move`** are administration paths: `answer` checks the owner before
  it reads anything of the body but its `team_ref`, and each function checks it again before it calls
  `open_a_move` or `close_a_move`, which the operator's `open_move` and `close_move` call as well: the
  owner's request passes `by_owner`, which the record then says, and the operator's command does not.
  `ticket_days` is read by `wire.rs` with the bounds `open_a_move` holds.
- **A team that is taken in counts** against the principal that takes it in, in `teams_created_at`, because
  applying `team.created` counts it for its `created_by`.
- **`said.rs`** has a line for a team taken in, for a move its owner opened and for one its owner closed. A
  `team.move_closed` in an entry that also holds a rotation is the rotation's; alone it is the owner's. A
  `member.joined` in an entry that makes a credential unknown and issues one is a take-in made again, and has
  a line of its own in the place of the join's. Such an entry always has a credential to make unknown: a
  principal that gave its own up ended its key by that.
- **`/v1/info`** lists `team.take_in` beside `team.admin`, and the conformance suite holds the three with cases
  C-53 to C-55 through the `rest` adapter.

## The record of where a team went

From 0.8.0 the contract's section 3c is two requests like any other (work item 341, ADR 0010): a server keeps the
record of where a team went, which until then only the Supabase and the filesystem backends kept, so a team on a
server is moved to another with the one command and its members follow. The sections above are the server a team
moves **to**; this one is the server a team **leaves**. BAP/1 does not change.

- **`/v1/team/move`** is an administration path (`Command::administration_path`): `answer` holds the caller to
  `owned_team` before any member of the request but its `team_ref` is acted on, so every other caller reads one
  refusal for a record, for a clear and for a request that reads as neither. What `answer` tells before that is
  the same for every caller and says nothing about any team: a body over the cap and one that is not one JSON
  object are `invalid_input`, a caller with no credential the server knows is `unauthenticated`, and a
  `team_ref` that is missing, empty or no string is `invalid_input`. **`/v1/team/moved`** is a team-scoped
  path, as a roster is: `member_team`, then the read. Neither is answered without a credential.
- **Two forms** of `/v1/team/move`, read in `wire.rs` in the order the stand-in reads them: `clear`, which when
  `true` goes with no `adapter`, `url`, `certificate` or `ticket` that is not null, while `false` and null are
  no `clear`; then the adapter, the url and the certificate within BAP/1's caps, then the ticket. A ticket is a
  `JoinSecret` that carries the request's `team_ref`, within `limits::MAX_MOVE_TICKET_CHARS`; what is not is
  `Error::not_a_move_ticket`, fixed words that name `ticket` and spell no format of a join secret: the
  adapter's redactor takes that format for a secret, and the person would read the hint as `[redacted]`.
- **Two records.** `team.move_recorded` holds the destination and the ticket; `team.move_cleared` names the
  team. Applying the first puts `Team.moved_to` in the place of the record the team had, with the record's own
  time as `recorded_at`; applying the second takes it away. A clear of a team that has no record makes no entry.
  Both end the retry key the team keeps for its owner (`State::apply`): only the owner is answered the request.
  No request reaches a kept key through a clear, because a team that keeps a key holds no record, and the rule
  is the same all the same.
- **The record changes nothing else.** No arm of `execute.rs` reads `Team.moved_to` but the two requests: a
  join, a registration and a send are answered as before. `/v1/team/rotate-secret` and `/v1/team/transfer`
  leave it. `take_back` appends `team.move_cleared` after the rotation, in the same entry, when the team has a
  record, and its answer then carries `move_cleared: true`, which the command's line says; a team with none is
  answered as it always was.
- **The ticket is kept whole.** It is the one secret that is not a hash: an active member is handed it. Its
  type, `record::KeptTicket`, serialises as the text and prints as `[redacted]`, so the debug rendering of a
  record, an entry and a state holds none of it, and the one way to its text is `expose`. `said.rs` writes the
  destination, cut and cleaned as a label is, and never the ticket. Keep both true: a new line, a new `Debug`
  and a new log call are where it would leak, and `rules.rs`, `said.rs` and `tests/server.rs` each look for the
  ticket's bytes.
- **Snapshots are format 3 or 4, by what they hold** (`snapshot::format_of`). A state with a `moved_to` is
  written as format 4. A state with none is written as format 3, in the bytes 0.7.0 writes: `Team.moved_to` is
  skipped when it is `None`. This build reads formats 1 to 4.
- **When an older binary stops being able to start.** Until a team's owner records a move, 0.7.0 and 0.8.0
  start on each other's directories. From the first `team.move_recorded`, a server before 0.8.0 does not start:
  it passes a format 4 snapshot over and refuses the log's record as a kind it does not know. Once every record
  is cleared and a snapshot has been written since, which a stop does, the newest snapshot is format 3 again and
  the older binary starts on it without reading the entries before it. Measured with the released 0.7.0 on
  2026-11-15 (`server/CHANGELOG.md`, section 0.8.0). A new member of `Team` that an older build must not drop
  without a word is a new format; one it may drop is not (the retry key, the bounds).
- **`/v1/info`** lists `team.move` beside `team.admin` and `team.take_in`, and the conformance suite holds the
  two with cases C-51 and C-52 through the `rest` adapter. The server's test of the suite names both cases.
- **The walk** in `rules.rs` chooses among the requests by a fixed seed, and asserts at its end that every
  rule was reached. Adding a request to its list is another walk: when the assertions name a rule it did not
  reach, give it a seed from which it does, as work item 341 did.

## The boards

The server keeps each team's board, the contract's section 3d: a set of change files that members push and read, each
once and in the order it came ([ADR 0056](../../decisions/0056-exchange-the-board-as-a-union-of-change-files-by-position.md),
[ADR 0057](../../decisions/0057-keep-each-teams-board-in-a-file-beside-the-log.md)). It folds none: nothing in the server
reads a board yet.

| Where | What |
| --- | --- |
| `brigade-core`, `board.rs` | Which paths and contents are taken, the position and running hash (`Mark`) and the cursor, the two requests' reading, and the records of a push. |
| `brigade-core`, `State` | `Team.board`, the mark alone: the file's name, the position, the hash. It answers `board_after`. |
| `brigade-server`, `boards.rs` | The files, `<data>/boards/<random name>`, one JSON line for each change, with an index in memory; what a push and a read are answered. |
| `brigade-server`, `engine.rs` | The two paths beside `answer`, and the order of the steps. |

- **The log makes a change durable, and the file holds what the log let go of.** A change is written to its file as its
  record is applied, and may be there before the log has it. That does no harm: a start cuts each file at the
  snapshot's position and writes the rest again from the log. The files are synced before each snapshot.
- **A change longer than an entry** goes as `board.piece` records, one to an entry, and is one with the last. A log that
  ends in the middle holds no such change. So a push may be several entries, the one request that is.
- **A start stops at a file that is not what the snapshot says**, and names it. A change that is not what was written
  when it is read back is answered `internal`, and the server's own log names the file.
- **A removed team's file** goes when no kept snapshot has its name in it. A file with a name of another form is left.
- **The snapshot is format 5** once a team has a board, and an earlier one otherwise, so that a server goes back as long
  as nobody pushed.

`a_server_killed_at_any_step_has_every_change_it_answered_for` in `engine.rs` starts a server on the directory as each
step leaves it, with and without what a power cut could take of the files; `tests/board.rs` kills the real process on
both logs. `internal/adapters/rest/stub/board_test.go` asks the stand-in and, in `make server-test`, the server the same
list of questions: a change of section 3d changes both and that list.

**The members' side** is Go: `internal/harness/boardexchange` compares the folder with what the server has, and keeps
that list and the cursor under `board-exchange/` in the state directory, once for each server and team; the watcher's
`board.go` does the exchange for a machine, one watcher at a time; `commands/workitem_exchange.go` is a command's two
seconds. `internal/harness/e2e/rest_board_test.go` runs all of it as processes, on the stand-in and in
`make server-test` on the server, and `scripts/experiments/E21-board-exchange.py` measures how long a change takes.

**Connections** are kept after a receive and the board's two requests, and closed after every other
(`keeps_the_connection` in `http.rs`). A request on a connection that is just being closed fails with no answer, so a
client sends on a kept one only what does no harm when it is made twice. An unused one ends after 60 seconds. A body over
1 MiB waits for one of eight places, which only a caller with a credential the server knows is given.

## Removing a team

From 0.9.0 the operator removes a team with everything the server holds of it (work item 332, ADR 0011). It is
the way to free a reference that was taken in by someone who is not the team, which a server that asks for no
creation token allows anyone: the team's own take-in is then a `conflict`, and `--take-back` would give the team
a secret its members do not hold. The contract does not change, and no request reaches the command.

- **`--remove-team <team_ref>`** is a job of its own kind between a stop and a start, as the import is
  (`Work::RemoveTeam`, `brigade_core::remove_team`). It refuses a team the state does not hold with
  `Error::no_such_team`, and the reference is compared as it was typed: nothing trims it, on the command
  line, in `main.rs` or in the rules, and a test holds each of the three. Its answer is what the command's
  line says: the team's name, the number of its active members, its owner with the label the roster showed,
  and `move_recorded` when a record of where the team went was there.
- **Two refusals are this command's alone**, because it cannot be undone. `options.rs` refuses the option
  given twice, where every other option keeps the last value it was given. And `main.rs` asks
  `engine::holds_a_record_key` before it locks or opens anything: the other commands make the data directory,
  with a key and a log, as a first start does, and this one makes nothing in a directory that is no server's.
- **One record**, `team.removed`, which names the team and holds nothing else of it: what goes is what the
  state holds of the team when the record is applied, as with a revocation by version. Applying it takes the
  team out of `State.teams`, and with it its memberships, sessions, messages, `move_ticket`, `moved_to` and
  `take_in_retry`. From the team that was taken out it then takes each of the team's own sessions out of
  `State.session_teams`, with no pass over the server's other sessions, and clears `Principal.retry_key_in` of
  the principal the team kept a key for. `State.principals` and `State.credentials` are left as they are: a
  credential names a principal that may be a member of other teams, as a revocation leaves them (the plan's
  section 4.8).
- **What a member is answered afterwards** takes no code. `member_team` refuses a team that is not there as it
  refuses a membership that is not, and `owned_session` tells a principal that is a member of nothing
  `unauthorized`, and one that is still a member of another team the uniform `not_found`.
- **No snapshot format.** The state after a removal holds nothing of the team, so `snapshot::format_of` reads
  as before: 3, or 4 when another team records a move. A 0.8.0 therefore starts on a directory on which a team
  was removed whenever the newest snapshot was written after the removal, which the command's own end does,
  and holds the state this build holds; where it has to read the entry, it refuses it as a kind it does not
  know. Measured with a build of 0.8.0 on 2026-11-15 (`server/CHANGELOG.md`, section 0.9.0). A record that
  leaves nothing in the state needs no format; one that leaves a member an older build must not drop does (the
  section above).
- **The gateways.** A gateway that was a member goes with the team, and nothing under `gateway/` is told. One
  whose configuration still names the team finds itself refused when it takes its place at the start, joins
  again and is refused, and says both (`turns.rs`). Its row in `<data>/gateway/state.json` stays, with its
  credential, and brings it back as the principal it was once a team of that reference is there again. In
  the stranger's case the configuration names the real team, whose gateways hold no row: their first join is
  refused for as long as no team of the reference opens to their secret, said in one line by the reference,
  and asked again each minute, so they join by themselves once the real team is there.
- **The line** is `main.rs`'s (`remove_team`), written through `note` as the other commands' lines are.
  `said.rs` has none: no request makes the record.
- **Tests.** `rules.rs` has the removal's two tests, and the walk removes teams among its requests: where a
  team is gone it holds that the entry is the removal alone, that no session is in the team, and that there are
  as many ways back to a key as keys. `tests/server.rs` has the stranger's take-in, the refusals, the removal,
  a start from the command's snapshot and a start that reads the entry from the log, on both logs, and what
  keeps a freed reference for its team. `tests/gateway.rs` has a removed team whose gateways were its members
  and are still configured, and the stranger's case with the real team's gateways configured; `turns.rs` has
  that case with the turns in the test's hands, for the minute a process test would have to wait.

## The app

From 0.11.0 people open a team's board in a browser (work item 586, [ADR 0060](../../decisions/0060-let-a-person-in-by-a-one-time-link-and-an-account.md)),
off until `--app-config` names whom they sign in with.

- **Who is let in is `brigade-core/src/access.rs`**, whose head has the rules: links, accounts, browsers, and what ends
  each. An act that ends a membership needs no line of its own there: `Team::prune_access` runs when its record is
  applied. The tests are `brigade-core/tests/people/access.rs`.
- **`brigade-server/src/app/` carries it**: `config.rs` reads the file, `provider.rs` speaks to Google and Microsoft and
  checks their tokens, `mod.rs` answers `/app/` and holds nothing about a sign-in that has begun, and `files.rs` builds into
  the binary what `make server-app` left in `server/app/built/`, the pages before the board among it. The app's requests are under `/app/api/` and outside the contract.
- **A provider is one entry of `Kind`** in `provider.rs`: its addresses, its issuer and what an account's key is made of.
- **The tests' provider is a stand-in** on this machine (`tests/common/door.rs`, `testdata/app/`), which a configuration names with
  `stand_in`. A real sign-in is by hand: change `provider.rs`, and make one with each provider before a release.

### Another tool's board

How a Trello board would look on ours (work item 758, [ADR 0123](../../decisions/0123-show-another-tools-board-by-the-code-that-would-write-it.md)).

- **`brigade-connect` decides, and does no I/O.** `trello.rs` is the one module that knows Trello's shapes, and gives a `Source`; another tool is another module beside it. `arrive()` makes an `Arrival` of a source, the
  team's board and what a person chose: the lists, the people, each card with its comments, and by name everything that does not come, or not whole. `Arrival::board` makes the board with the writer that will write it.
- **A new rule gets a made-up board** in `testdata/boards/<name>/`, with what Trello would answer (`1.board.json`, `1.actions.json`, `2.` for a second board), `here.json` for what the team has already, and `answer.json`, which
  `BRIGADE_WRITE_ANSWERS=1 cargo test -p brigade-connect` writes. Read what is another than it was. No board there is anybody's, and no made-up password has the shape of a real key.
- **What is taken out of a text is never said**, not in an answer, an error or a log: only on which card it was.
- **What looks like a password never gets past `withheld.rs`.** A new way of writing one is a line in its tests: behind "password:" in doubt everything goes, and a test puts one there in thousands of mixes of signs, tags and line breaks.
- **A stranger wrote it, so it is read in `apart()`** (`apart.rs`). A panic ends the server everywhere else (`end_at_a_panic` in `main.rs`). In there it stops: at its card, which is then named as one that could not be read, or at
  the look. New code that reads what another tool sent belongs in it, and changes nothing of the server's there.
- **The app asks `look`** (`Folds::look`). The team's board is copied, and the look is made beside it, so that nobody of the team waits. It is a feature in trial, for the team's owner.

### Reading Trello

What the server asks Trello, and of whom it is told ([ADR 0125](../../decisions/0125-know-whose-a-trello-board-is-by-a-list-with-a-word-of-ours.md)). It asks with `GET`. It changes there for which boards Trello calls it (`POST` and `DELETE` of `/1/webhooks`), and a team's cards once its owner lets it ("Staying in step with Trello", below).

- **`brigade-connect` has the questions and reads the answers**, with no I/O: `trello/asks.rs` is every address, and `trello/way.rs` what is read before a board is looked at: which boards, who added the account, who named a list.
- **`brigade-server/src/trello/` asks.** `calls.rs` has the pace for the whole server, the key and the token in a header, and `Trouble`, the one word for what became of a question. `reading.rs` reads a board in pages. `mod.rs` holds what was seen, whose it is and what was read, all in memory. `check.rs` is `--check-trello`.
- **No error and no line of the log has a text of Trello's**, and `Trouble` can hold none. A new kind gets a sentence for a person, one for the operator where they can do something, and a word in the app's `from-trello.ts`.
- **An answer is read in `apart()`**, by `Calls::read`.
- **Trello's limits**, as its answers name them: 100 questions in 10 s for a token, 300 for a key, and 100 in 15 minutes for what is under `members/`. So the boards are asked for every 11 s at most (`ASKED_EVERY`), while an owner's page waits, and otherwise once a minute while a board is here. Whoever presses for a fresh answer waits for the next question (`boards_anew`).
- **The tests' Trello** is `tests/common/trello.rs`. It pages, limits and refuses as the real one was seen to, and answers no question that it does not know. `stand_in` in the configuration names it, on this machine alone. The app's tests on the built server have a smaller one, `atTrello` in `app/test/real.ts`.
  After a change of what is asked, try it once with the real one: only a question that is new there shows whether Trello takes it.

### Reading Jira

Three hosts answer: the site says its id to anybody, `auth.atlassian.com` gives a pass of an hour for the server's id and secret, and `api.atlassian.com` answers whoever has one.

- **`brigade-connect` has the questions and reads the answers**, with no I/O: `jira/way.rs` is the way in, and `jira.rs` reads a space. Nothing outside has a member or a word of Jira's.
- **`brigade-server/src/jira/` asks.** `check.rs` is `--check-jira`. Its sentences are the designer's, and `tests/jira.rs` holds them whole.
- **The rights are in the answer that gives the pass.** They are looked at before anything is asked with it: Jira refuses an id that lacks a right as it refuses a wrong pass.
- **Whose a space is** `jira/mod.rs` keeps in memory, for each team the code, the key and what was found. Before the code is found nothing it says depends on why there is none, and a test holds that for each reason. A team gets another code only after a space had the one before, or after its hour: otherwise somebody could ask for codes until one is that of another team's space.
- **The app's dialog** is `page/from-jira.tsx`. It asks again and again as Trello's does, with `useAsked` in `from-trello.tsx`.
- **The secret goes to `auth.atlassian.com` alone,** in the body, and the pass to `api.atlassian.com` alone, in a header. A test holds both.
- **What goes back to Jira** ([ADR 0159](../../decisions/0159-write-a-spaces-changes-to-jira-after-a-yes-of-its-own.md), [ADR 0163](../../decisions/0163-send-texts-to-jira-in-its-form-and-new-work-by-a-second-yes.md)) takes the road of [what goes back to Trello](#staying-in-step-with-trello), with `jira/writes.rs` in `brigade-connect` for the requests. What can be refused by itself is a request of its own there. Five things are Jira's own. The look at an issue that something goes to asks for the steps that are open to it (`going` in `jira/reading.rs`), and `back.rs` picks one or says why there is none. Jira does not say who moved an issue, so the server remembers where a step of its own leads until it has read the issue again (`steps` of `Went`): what somebody does here meanwhile stands then. Of the title, the text and who has it, Jira does say who changed them, so those are known as ours by its history (`jira/history.rs`), which is asked for by field and never for comments or files.
  A text goes as Jira's tree of nodes (`jira/tree.rs`), the way back of `jira/text.rs`: what the one makes the other has to read as the same Markdown, or each look would find a change, and the tests of `tree.rs` hold the two together. And nothing goes while the part `jira` of the app's file has no `"write_back": true`: `With::here` ends each owner's yes there, and `Question::Followed` leaves it out of what the page is told.
  The app has the page's part in `page/to-jira.tsx`, and the sentence for each reason in `staysInJira` of `core/in-step.ts`.

### Staying in step with Trello

What changes at Trello changes here ([ADR 0127](../../decisions/0127-hold-another-tools-board-against-prints-of-what-it-said.md)).

- **A match that is put right is a difference, and no work order** (work item 769). `people.elsewhere` says who somebody there is now, and each card says who they were taken for. `put_right` in `brigade-connect/src/right.rs` compares the two and writes one change for each work item, with `theirs.old` set; `app/right.rs` in the server goes through each board once after a start and again after each word of an owner, also while the board is paused or cut off. `follower.rs` does the same before it judges a card. So a server that ends in between loses nothing, and a change at Trello finds the card right. Who somebody is comes from the engine (`Board::known`) and not from the board's files, which every member can write. A work item goes along only when the card gave it (`Item::said`), and nobody here gave it to the same person after that (`Item::ours`). The history's line is the board's own (`Item::put_right`, `putRight` in Go): it names nobody as the one who said it, because a file with `theirs` proves nothing. A change that says anything else beside it is news like any other. `Event::is_quiet` keeps the line out of "What changed", and `lastOf` in the app out of Home.
- **Work that nobody touched in the other tool says why it ended or is back** (work item 892). Jira knows the reason and the board does not: a version or an epic that is out or is not, or 14 days. `Judge::weighs` in `brigade-connect/src/jira.rs` gives it, and the change carries it as `theirs.why`: `version`, `epic` or `days`, and nothing where somebody is known to have done it. Both readers make the words of the history of it (`whyItStands` in Go, `why_it_stands` in Rust); a word that one does not know says nothing, and a Brigade from before shows the change without it.
- **Home has one line for a release that came out in another tool, and one for a release that was taken back.** `came_out` and `taken_back` in `brigade-board/src/view.rs` say which work the line stands for (`with_it`): what was changed last by that release alone, whenever it came out or was taken back, so also what ended with it and does not come back. Ten releases have a line at most, as many as Home has room for. `told_last` leaves out what somebody published here; the line for those as well is that one condition.
- **`follow()` in `brigade-connect/src/follow.rs` is the one judge**, with no I/O: from what Trello says now, the prints of what it said before and the team's board it makes the changes. An event, a call or a time says only where to look, and never what is so. A print says only that a card can have changed: whether that is news, the board itself says (`Item::said`, `Item::elsewhere`), because a server can end between the writing and the keeping of its prints. For the same reason a print counts only beside the changes of the tool that it was taken with (`Said::so_far`). Whatever is written to the tool from here has to be in those two as well, or its next change counts as known. Of two who changed one thing the later one holds (`Item::ours` against the time in the tool's history); the change that lost still writes down where the card is there (`Elsewhere::list_key`). A card that was open and is archived now is judged once more like an open one before it ends: what somebody wrote right before is read then or never. A look at the whole board says of an archived card no more than that it is archived (`SourceCard::is_in_part`), so such a card is judged by nobody until it was asked for by itself. A card in a list that the board's answer does not name yet waits for the next look in the same way. When a board is brought again, `go_on` in `arrive.rs` leaves what each card said here before, and the look after it finds the difference and writes it as news.
- **`brigade-server/src/app/follower.rs` says when to look:** when Trello calls, once a minute at the boards that changed, and at a whole board once an hour, after a start and after a break. `trello/looks.rs` asks. No time says how the lists stand, so a look that saw them otherwise than the minute's question did has the next minute look again, and `Rows` has no card of an archived list. `app/kept.rs` keeps the prints in `trello/` of the data directory. A lost file costs one whole reading.
- **Before a board is read** the account has to be on it since the same moment as before (`is_on_since`). Trello shows a public board to anybody, so an answer proves nothing. When it was taken off, moved away or closed, the board is cut, and the engine keeps that with the connection.
- **What the page says** is worked out as it is asked for (`Question::Followed`). What differs from the card is `follow::differs`, and is kept nowhere.
- **What goes back to Trello** ([ADR 0131](../../decisions/0131-write-a-boards-changes-to-trello-after-a-yes-of-its-own.md)) is worked out in `brigade-connect/src/back.rs`, with no I/O and no word of Trello's. `due()` says from the board alone what is another here than the tool said last and was set after the owner's yes, and `way()` holds it against the card as it was just read. `trello/writes.rs` makes the requests of it.
  In `follower.rs`, `goes_back` reads the cards, writes, and has `follow()` judge them once more, which is how the change files learn what Trello says now. So no list is kept of what waits. `Went`, in the file with the prints, has what went as keyed numbers: a field that Trello gives back in another form is not sent for ever. A new field to send needs its place in `Field`, `due()`, `One::set` and `writes.rs`, and a sentence in the app's `staysSaid` for each new reason in `Stays`.
- **The files on a board's cards** ([ADR 0133](../../decisions/0133-bring-the-files-of-a-trello-board-a-day-after-an-owner-saw-that-they-come.md)) are no part of `follow()`. `to_do()` in `brigade-connect/src/attached.rs` says from the cards and the team's board which are to come, which stay and why, and which go here because they went there. `app/follower/files.rs` does it, one at a time and never in a look's way, and keeps nothing on the disk but the files.
  A new reason for one to stay is a word in `Stays`, in `Why` there, and a sentence in the app's `files-come.ts`, for the look, the page and the work item.
- **The tests move the time back** and wait for none (`Site::after`). A new way in which Trello can answer goes into `tests/common/trello.rs`.

## The gateways

From 0.2.0 the mail and Slack gateways are part of the server (the plan's section 4.6), off until
`--gateway-config` names their configuration.

- **Two layers.** `brigade-gateway` is every rule and every word, ported from `supabase/functions/_shared/` and
  from the four handlers, and checked against that TypeScript by running both over generated inputs. A change to
  what a gateway says or decides is made there, with its test, and the Edge Functions' copy changes with it while
  the two exist. `brigade-server/src/gateway/` is the I/O and nothing else: `config.rs` reads the file (secrets by
  path), `state.rs` keeps the gateways' own records in `<data>/gateway/state.json`, `../outbound.rs` makes one HTTPS
  request, `member.rs` is a gateway acting as the member it is, `presence.rs` joins and keeps its session,
  `slack_in.rs`, `slack_out.rs`, `mail_in.rs` and `mail_out.rs` are the four handlers, `turns.rs` the loop,
  `endpoint.rs` the addresses, and `refusals.rs` what keeps a stranger's refused requests from filling the
  log: one line a minute for each kind, with the count.
- **Microsoft Teams** ([ADR 0098](../../decisions/0098-give-microsoft-teams-a-bot-in-each-organizations-own-directory.md)) has no
  Edge Function behind it and is written here first. `msteams.rs` is the bot: whether a request's token is Microsoft's
  (with `jwt.rs`, which the board's sign-in uses too), its own tokens, who a person is, and what a Teams team's channels are. `msteams_in.rs` learns from a
  request where a person or a Teams team is reached and carries what people write, `msteams_out.rs` is the turn that posts, and `msteams_channels.rs` has the tests of channels, both ways. Its records are in
  `<data>/gateway/msteams.json`, a store of the same form, so that `state.json` gets no kind an earlier server does not
  know. The app that people add is `server/msteams/`, held against Microsoft's schema by `scripts/ci`.
- **A gateway is a member.** It joins a team with the join secret, registers one session (`slack-gateway` with
  harness `gateway-slack`, `mail-gateway` with `gateway-email`) and acts only through the engine's request path
  with its own credential. Nothing in `gateway/` reads or writes the state: a rule a member is held to holds a
  gateway.
- **The loop** receives for each gateway every two seconds and keeps its session with a heartbeat every minute.
  It does not listen to the engine's change signal, which its own heartbeat would move.
- **The endpoints** are outside `/v1/`: `POST /gateway/slack` (the Events API and the slash command, by Slack's
  signature) and `POST /gateway/mail/resend` or `/gateway/mail/postmark` (the provider's webhook, by its
  signature or its secret). Nothing of a request is parsed before it is authenticated, with one exception: a
  body of at most 4 KiB that is Slack's `url_verification` handshake is answered unsigned, which is what lets an
  operator create the Slack app. Postmark's secret is in a header or the path and is checked before the body is
  read. Each request runs in a task of its own, because Slack hangs up after three seconds and hyper drops the
  request of a caller that has gone; 64 run at once, and one more is answered 503 and delivered again.
- **Once, and never lost.** A delivery is written down as done only when it is: the engine took the message and
  the thread row is recorded, or the person was given their answer. While it is being carried its id is held in
  memory, and the same delivery arriving again is told to come later. So a stop or a crash at any point leaves
  either a finished delivery or one the provider delivers again, and the send's idempotency key (the provider's
  own id) keeps a second carry from being a second message. A stop waits for the carries that are running,
  within the drain it gives connections. A delivery that is dropped or ignored is not written down at all.
- **Where it departs from the functions.** A reply address carries a server's message id, which is not a UUID.
  The mark is written after the carry and not before it, as above. The mail gateway sends neither a bounce nor a
  command's answer to an address of its own (the inbox or a tag of it, the public address, the From), so an
  address that forwards to the inbox cannot make it answer itself; the functions guard the inbox only (work item
  271). A Slack request leaves out a team whose gateway is no longer its member and serves the others, saying
  that one team's sessions cannot be reached, where the functions fail the request for every team: on a server a
  team's owner can put its gateway out, by a rotation and a revocation by version (0.4.0). Everything else is the
  functions' behaviour, their oddities included: a Slack `429` is final, and a `to:` line on a reply starts a new
  thread.
- **Tests.** `tests/gateway.rs` starts the binary with a stand-in Slack and a stand-in mail provider on loopback,
  which the configuration's `api` members point the gateways at; the client speaks plain HTTP to loopback and to
  nothing else.

## Release it

The server goes out with the plugin, under the same number and the same tag: [Cut a release](../release/cut-a-release.md). What a change here
adds to that:

- Its entry stands in [`CHANGELOG.md`](../../../CHANGELOG.md) under `### Server and app` of the `## [Unreleased]` section, and the Project
  Owner's line at the section's top says what the operator has to do.
- Nobody writes `server/VERSION`, the version in `server/Cargo.toml` or the lock file's by hand: `make release` does, and a test holds the first two equal.
- After a release that changed the server, the directory its binary leaves is written and landed, so that every later build is
  held to what that release wrote: the command is in [`server/testdata/stored/README.md`](../../../server/testdata/stored/README.md).

Up to 0.19.0 the server had releases of its own, with tags `server-v<version>` and a list of changes in
[`server/CHANGELOG.md`](../../../server/CHANGELOG.md). Those stay as they are.

## What stays true

- A request that changes something becomes one entry of records: the log holds all of a request's records or
  none. A push of a board's changes alone may be several, each of whole changes or a piece of one. The entry is appended and synced before the request is answered, and a failed append ends the process:
  the state is never ahead of the log.
- Entries are numbered from one, inside what the seal covers, and a start refuses an entry that is not the one
  after the last it applied. A log that was read wrongly, with an entry skipped or handed over twice, stops the
  start; it is never believed.
- A request is checked in the stand-in server's order (`internal/adapters/rest/stub`): the path, the body's size,
  that the body is one JSON object, the credential, the creation token, the membership of the team it names,
  then its shape and the rules. Nothing of a body is read beyond its members' names before the credential is
  known, and a member no rule reads is never read at all.
- `State::apply` cannot fail, reads no clock and draws nothing. Time and every new identifier are in the record.
  `the_same_records_make_the_same_state` in `rules.rs` holds this; a rule that needs the time takes it from the
  record, and retention's sweep is part of applying one.
- A record and a snapshot each name the version of their format, and a reader refuses a version it does not know.
  A snapshot's checksum covers its position, and its position must be the one in its name.
- Every record and every snapshot a released server wrote is read by this build, and written by it with the
  same members (work item 385). A member added to a record or to the state needs a default and is written
  only when it has something to say, or every data directory there is refuses the next release. Without the
  default, `every_entry_a_release_wrote_is_read_and_is_written_the_same` or its neighbour for snapshots fails
  with the member's name; a member that is always written fails them too, and is then a decision to write
  down, since a build before it reads a state without it. The start test in `brigade-server` holds one thing
  more: a snapshot this build cannot read is passed over without a failure, and the start goes on from an
  older one or from the log's beginning, which a feed that was shortened no longer holds.
  [`server/testdata/stored/README.md`](../../../server/testdata/stored/README.md) says what the directories
  hold, and which two kinds of record they do not.
- No entry is longer than `record::LONGEST_ENCODED_BYTES`. The server refuses to start on a log that takes less,
  and a member BAP/1 gives no cap (`harness`, `harness_version`) has one of the server's own.
- A change to the contract lands in one commit with the adapter, the stand-in and a green conformance run.

## Cavalry

- The pin is one commit, named twice in `crates/brigade-log/Cargo.toml` (`cavalry` and `cavalry-log`). Nothing in
  Cavalry is frozen before its 0.1.0.
- A new pin has to open, in place, the directory the pin before it wrote. Brigade's gate holds it on the feed
  a release left (work item 387): `this_build_starts_on_the_feed_a_release_left_killed_and_the_feed_goes_on`
  in `crates/brigade-server/tests/stored.rs` starts this build on the data directory that the released 0.9.0
  left on the Cavalry feed when it was killed. It reads the entries after that server's newest snapshot out of
  that server's recordings, ends at the position and with the state that server reached on the same
  directory, takes a new team, and reads the old recordings and its own in one read.
  [`server/testdata/stored/README.md`](../../../server/testdata/stored/README.md) says how the directory is
  kept and written. Cavalry's own gate (`conformance/upgrade/log-directory.sh`, Cavalry's work item 362) has
  one older tree write a directory and holds that Cavalry's `master` opens it; that older tree is
  `620a2e29`, the pin of 0.9.0, which the server left on 2026-11-22. Before the next move of the pin, check
  that the tree Cavalry's gate writes from is the pin being left: it covers no other.
- A pin that cannot open the directory is not moved to, no release is made on it, and operators stay on the
  release they have. No command starts a log again from a snapshot, and none is built until a change of the
  format needs one (ADR 0016, the owner's ruling of 2026-11-22; the pages and the plan promised one until then,
  and a start has only ever read the log from a snapshot's position).
- `Shape` in `crates/brigade-log/src/feed.rs` is the one switch between pins. At the current pin, `d265af82`,
  a channel names its term length and a recording connects a publication whose channel names `ssc`: the
  feed's terms are 1 MiB, a log is three of them, and the server reads nothing of its own feed. Up to server
  0.9.0 the pin was `620a2e29`, where every term was 16 MiB and the server subscribed to its own feed so that
  the feed took appends; the comment on `Shape` has both. A directory that such a server wrote holds
  recordings with 16 MiB terms until snapshots have covered them, and a start reads them back beside its own.
- Every page of a log is memory from the moment it exists, and a driver that cannot create one starts all the
  same and refuses every append. So the server checks the room of the driver directory's file system first and
  refuses to start with the number: 21 MiB for a feed of its own shape, and 201 MiB while the directory still
  holds a recording with 16 MiB terms, because a replay's log has the terms of its recording: the catalog
  says how long they are. The check comes before the driver opens the log directory, which a driver changes
  as it opens it, so a start that is refused for the room has touched nothing. A container's default
  `/dev/shm` is 64 MiB;
  `docker run --shm-size=256m` or `--driver-dir` on a disk. The default driver directory is a name on
  `/dev/shm`, where any user of the host can make a file, so the server makes it private itself and refuses one
  that exists and is not a directory of its own user's.
- Every run is a new recording, on one line of positions. A restart reads the earlier recordings back through a
  replay over `cavalry:ipc`. A process held still for more than ten seconds comes back with its Cavalry client
  closed: the next append connects again and offers only the records the feed does not hold.
  It waits for two things first, fifteen seconds at most (work item 763). All threads go on at once, and until the
  driver's has run its heartbeat is as old as the hold, for which Cavalry refuses a client: the driver is this
  process's own, so it is alive and stores a new one at once. And the driver keeps the closed client's
  publication until it times that client out, ten seconds after the client's last sign of life: a feed added
  before that would not connect, because its recording would be of the old publication. The driver's own
  counter `client.timed_out` says when. A hold that falls into an append leaves the client open and its waiting
  overdue, so such an append waits once more; a disk that really stands still therefore ends the server after
  about twice the time. A hold still ends it, with nothing lost, where it falls into the moment in which a
  snapshot rolls the feed, or where a second one follows before the feed is connected again.
- The reader (`play` in `feed.rs`) takes a replay as read to its end when the last frame it was handed ends
  there, or when the replay's image has stood there in any pass of its loop. It keeps the image's position
  across the passes because the driver withdraws the image once it is read to the end of stream, and `replay
  stopped` can reach the client after that. A recording ends in a term's padding when the feed is stopped or
  loses its client in the moment after an offer met a term's end, or is killed there once the recorder's own
  sync, a second after the last one, has covered the padding. Such a recording has no frame at its end, so
  only the image says that the end
  was read (work item 375: a reader that looked for both in one pass failed 9 of 12 starts on such a
  recording). A test in `feed.rs` writes such a recording and reads it back twice: with the replay's end
  told only after the image has gone, and as the server asks. It holds that the position is kept. It does not
  hold where the reader looks at the image, which is right after the frames' poll and before any other; the
  comment there says why.
- The read back is held by tests in `feed.rs` that kill a process (work item 384). The test program starts
  itself again as the process that appends: records from 8 bytes to 300 KB, so one frame and more frames than
  one poll of the reader takes, one to three to an append. The test kills it with `SIGKILL` and opens the
  directory as the next start does. Every record read back must be the process's next one, byte for byte, and
  every record whose append returned must be there at the position the append returned; after them come at
  most the records of the append the kill was in. Four kills: after 20 MiB on one recording, which crosses the
  term's end; after rolls and purges, with the two snapshots a server keeps, read from the newest and from
  the one before it, which lies in the middle of a recording; at four moments of a roll; and right after a
  term's padding. Under the pin of 0.9.0 that last kill left a recording that ended in padding, which was work
  item 375 from a real kill. The driver of the current pin cuts a recording that a crash left live to the
  last position a sync covered (Cavalry's ADR 0144), and its recorder syncs by itself one second after a
  recording's last sync. So a kill before that sync leaves the feed ending at the last record answered, and
  a kill after it at the term's end, which is work item 375 from a real kill again. The test kills twice. The
  first kill comes as soon as the padding is written and is held to neither end, because the second runs from
  the last append's sync. The second comes once the process has seen a sync cover the padding and is held to
  the term's end. Both hold the same records and the catalog's stop where the read ended.
  A reader that drops a frame, one that ends a record with its poll and one that stops at a
  term's end each turn them red. They take their sizes from `SHAPE`: they ran at 16 MiB terms under the pin
  of 0.9.0 and run at 1 MiB now. Like the server's process tests they put the driver directory in the
  temporary directory, which needs the driver's room (the number is above) for each test running at a time.
- A recording that is live cannot be let go of. So when a snapshot is taken and the live recording holds
  `--feed-roll-bytes` or more, the feed is rolled into a new recording at the same position, and the recordings
  that end before the oldest snapshot the server keeps are purged. The newest stopped recording always stays:
  the next start reads where the feed begins from it.

## Not built yet

There is no standby instance (phase 4).

## Known limits

Found by two reviews of the code on 2026-11-12 and left for a decision or a measurement:

- One principal is bounded from 0.6.0 (ADR 0004; `brigade-core`'s `limits.rs`): five teams created and 120
  sessions opened in an hour, both counted in the state from the log's record times, and five failed joins in
  fifteen minutes, counted in the process's memory by `attempts.rs` because a refusal makes no record; a
  gateway's join, the one that may not own, is not counted. A caller
  with no credential is a new principal each time and is held by none of them, and nothing bounds the
  principals a join secret or a move ticket makes or the teams a server holds: a limit by address is the
  proxy's.
- A team that moved away stays on the server it left, with its messages and its gateways, until the server's
  operator removes it there (`--remove-team`, from 0.9.0; ADR 0011): no request ends a team, and its owner
  cannot (ADR 0010). The record of where it went is followed one move at a time: a member whose machine missed
  a move does not follow the next.
- Nothing bounds how often a team's owner records where the team went: ADR 0004 counts no record, each one is
  an entry of the log, of 17,649 bytes at the caps (measured on the file log on 2026-11-15), and only the state
  keeps one. A bound needs a `rate_limited` reason that BAP/1 4.6 does not list and a count in the state, so
  work item 341 built none.
- On a server that asks for no creation token, a stranger can take in a team under a reference that is not
  theirs, with a secret of their own, and the real team's take-in then answers `conflict` (ADR 0006;
  `docs/security.md`, section 20). A creation token keeps a stranger from it. From 0.9.0 the operator removes
  such a team (ADR 0011), and the reference is then free for the stranger too, until the server asks for a
  token or holds the real team.
- What a removed team held stays in the data directory after the removal: in the snapshots that are still
  kept, until two later ones have replaced them, and in the log's earlier entries, which the file log keeps for
  good and the feed lets go with its recordings. Nothing rewrites a log.
- A take-in whose answer is lost is made again with its retry key and owns the team (ADR 0006). Without the
  key, from a client that sends none or a machine that lost the file, the request made again joins as a
  member, and the operator names the owner with `--set-owner`.
- A take-in made again makes the credential before it unknown. A request that is delivered a second time
  after its client kept the first answer, by a proxy that sends it again, and before the owner's first
  request that leaves a record, leaves that client with a credential the server does not know and no key
  file (ADR 0006). After that record the key has ended, and such a request is a stranger's join.
- An entry that fails its seal refuses the start, wherever it is in the log. Whether a power loss can leave such
  an entry at the feed's tail depends on Cavalry's recovery of a recording, which is not tested here, and no
  power loss on a real disk has been tried: no session had a machine whose power it could cut, and the owner
  ruled on 2026-11-24 (work item 313) that the pages name it. The operator's page says what to do then.
- The seal has one key and no rotation. Nonces are random, which is sound for about four thousand million
  entries under one key: decades at a team's pace, and a number to revisit before then.
- A request nested more than 128 levels deep is refused, where the reference reads 10,000.
- An idempotency key is kept for eight days after its use, as long as its message can be, and not for the
  session's life as the filesystem adapter keeps it.
- Every entry appended wakes every receive that waits, and each asks the engine again. So does it every read of a
  board that waits.
- Nothing caps what a team's board adds up to (ADR 0004's rule): one principal is held to 64 MiB of new changes in an
  hour, in memory. A start reads every board's file through once.
- A member that opens all 1,024 connections, asks each for a page of a board and reads none of the answers has the
  server hold up to about 2 GiB for the 90 seconds a request has (measured on 2026-12-23).
