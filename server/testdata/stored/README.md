# What released servers left on the disk

Each directory here is named for a released version of the Brigade server and holds what that server left
behind (work item 385):

- `data/` is its data directory after it stopped: `record.key`, `log/records.log` and `snapshots/`, and from
  0.11.0 on `boards/`, a file for each team that has a board. It ran on the file log.
- `entries.jsonl` is that log opened with that key, one entry to a line, so that the stored form of a record
  can be read here and seen in a diff. A test holds that the lines are the bytes the sealed log holds.
- `feed-data/` is its data directory after it was killed on the Cavalry feed (work item 387): `record.key`,
  `snapshots/`, from 0.11.0 on `boards/`, and `feed/`, which is Cavalry's own: the catalog, and an index and a file for each recording.
  A recording's file is 128 MiB long whatever it holds, and all of it past the first kilobytes is zeros that
  the disk never stored. It is kept up to its last byte that is not zero, and `feed-lengths` has the length to
  give it back; the test does that, and the zeros return as a hole.
- `feed-end.json` is the snapshot that server wrote when it was started again on the feed it had left: what
  the release itself made of that directory.

Every build is held to every directory. `crates/brigade-core/tests/stored.rs` reads each entry and each
snapshot's state and writes them back the same. `crates/brigade-server/tests/stored.rs` opens the sealed log,
starts the server on the directory, and holds that from the release's older snapshot it reaches the state the
release had. `make server-test` runs both. A member added to a record or to the state without a default fails
them with the member's name, where it would otherwise be a server that does not start on an operator's
directory.

The same file starts this build on the feed: it reads the entries after the release's newest snapshot out of
the release's recordings, ends at the position and with the state of `feed-end.json`, takes a new team, and
reads the release's recordings and its own in one read. That is what stands behind a move of the Cavalry the
server is pinned to: a pin that cannot open the feed a release left fails here, and is not moved to.

A directory is never changed and never removed: what a release wrote is somebody's data until they say
otherwise.

## What a directory holds

The scenario is `first_run`, `between_the_runs` and `second_run` in `crates/brigade-server/tests/stored.rs`: a
team whose sessions hold pending and acknowledged messages, a session with every fact a registration carries,
a session closed and opened again, a team with every record of its administration, teams taken in by the
operator and by a request, and a team the operator removed. From 0.11.0 on `a_board` and `the_board_goes_on` add a
team with a board: changes pushed by its members, one of them longer than an entry, and people who come to it in
a browser with a link and an account of the stand-in providers (`common/door.rs`). It is run twice: on the file log, stopped at the
end, and on the Cavalry feed with a snapshot every eight entries and the feed rolled at each, killed at the
end. So the feed's directory holds what a server's does after months: recordings one after another, the
earliest purged, and a last one that the kill left live with entries no snapshot covers.

The log of 0.11.0 holds 34 of the 36 kinds of record. The two it does not hold are `team.move_recorded` and
`team.move_cleared`: a recorded move keeps the move ticket whole, in the log and in the state, and a ticket has
the shape of a join secret, which no file of this repository holds. Their bytes are written by hand in
`crates/brigade-core/src/record.rs` and `crates/brigade-server/src/snapshot.rs`.

Nothing here is anyone's secret. `record.key` is not a key a server made: the writer puts the test's own
key there before the released server first starts, as an operator gives a second instance a copy of the
first one's key. It is the 32 bytes `brigade-stored-form-test-key-385`, which are in the test's source for
everyone to read, and a test holds that every directory here is sealed under that key and no other. The log
holds the hashes of credentials and join secrets of a server that ran for two seconds on a developer's
machine, and never a credential or a secret; the hashes of accounts, links and cookies in it are of people who
do not exist, at `example.com`. The join secrets of the two teams that "live elsewhere" are made
up by the scenario.

## Writing the directory of a release

Whoever cuts a release that changed the server runs `work_item=<n> scripts/release-stored.sh <version>` right after it, as a step of the cut
([Cut a release](../../../docs/developer/release/cut-a-release.md#the-directory-of-the-released-server)). It does everything below and pushes.

By hand it is this, from the repository's root, with the version in place of `0.74.0` (the tags of the servers up to 0.19.0
are `server-v<version>`):

```sh
git worktree add --detach ../brigade-server-0.74.0 v0.74.0
(cd ../brigade-server-0.74.0/server && cargo build --release --locked -p brigade-server)
cd server
BRIGADE_RELEASED_SERVER="$PWD/../../brigade-server-0.74.0/server/target/release/brigade-server" \
  BRIGADE_STORED_OUT="$PWD/testdata/stored/0.74.0" \
  cargo test --locked -p brigade-server --test stored -- --ignored write_the_directory
cd .. && git worktree remove ../brigade-server-0.74.0
```

A binary from the GitHub release does as well as one built from the tag. When `master`'s scenario asks for something that the release does not have, run the third command in the tag's own tree, and take
the directory from there. Then add its line to the list below, run `make server-test` and
commit the directory. The test `every_release_that_is_out_left_its_directory` asks for it from the first
change that puts work under `## [Unreleased]` in `CHANGELOG.md` after the release: from then on that
release is out, and a build that nothing holds to what it wrote is what this directory is against.

A release whose section says that the server did not change leaves none: its server is the one before under another number.

A change that brings a kind of record adds what makes one to the scenario, and names the kind in `NEW_AFTER` in `crates/brigade-core/tests/stored.rs` with
the last release that does not have it. Once the directory of a later release is kept, its log has to hold one. The earlier directories stay as they are.

## The directories

- `0.9.0`: written on 2026-11-22 by the server built from the tag `server-v0.9.0` (commit `c009f190`) with
  `cargo build --release --locked`, on macOS, arm64. On the file log, 45 entries and three snapshots of format
  3. On the feed, written the same day by a second run of the writer, for work item 387: recordings 6 to 8 of
  nine with the last live, in the format of Cavalry at `620a2e29` and with its 16 MiB terms, three snapshots,
  and the feed's end at position 20416.
- `0.10.0`: written on 2026-11-22 by the server built from the tag `server-v0.10.0` (commit `020dc2fd`) with
  `cargo build --release --locked`, on macOS, arm64, by one run of the writer. On the file log, 45 entries and
  three snapshots of format 3. On the feed: recordings 6 to 8 of nine with the last live, in the format of
  Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 20416.
- `0.10.1`: written on 2026-12-07 by the server built from the tag `server-v0.10.1` (commit `567788a9`) with
  `cargo build --release --locked`, on macOS, arm64, by one run of the writer. On the file log, 45 entries and
  three snapshots of format 3. On the feed: recordings 6 to 8 of nine with the last live, in the format of
  Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 20416.
- `0.10.2`: written on 2026-12-13 by the server built from the tag `server-v0.10.2` (commit `3c0112b6`) with
  `cargo build --release --locked`, on macOS, arm64, by one run of the writer. On the file log, 45 entries and
  three snapshots of format 3. On the feed: recordings 6 to 8 of nine with the last live, in the format of
  Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 20416.
- `0.11.0`: written on 2026-12-25 by the published `brigade-server_0.11.0_darwin_arm64` of the release `server-v0.11.0`
  (commit `31f2bcaf`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 75 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 140416.
  It is the first with a team's board.
- `0.11.1`: written on 2026-12-26 by the published `brigade-server_0.11.1_darwin_arm64` of the release `server-v0.11.1`
  (commit `e9c987fb`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 75 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 140416.
- `0.12.0`: written on 2026-12-27 by the published `brigade-server_0.12.0_darwin_arm64` of the release `server-v0.12.0`
  (commit `5870a680`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 75 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 140416.
- `0.13.0`: written on 2026-12-27 by the published `brigade-server_0.13.0_darwin_arm64` of the release `server-v0.13.0`
  (commit `80214e20`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 75 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 140416.
- `0.14.0`: written on 2026-12-27 by the published `brigade-server_0.14.0_darwin_arm64` of the release `server-v0.14.0`
  (commit `465fb2c9`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 78 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 141280.
  It is the first with `person.put_note_away`, a comment that somebody put away from their Home.
- `0.15.0`: written on 2026-12-28 by the published `brigade-server_0.15.0_darwin_arm64` of the release `server-v0.15.0`
  (commit `301faccf`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 78 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 141280.
- `0.16.0`: written on 2026-12-28 by the published `brigade-server_0.16.0_darwin_arm64` of the release `server-v0.16.0`
  (commit `2b3bbf78`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 78 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 141344.
  It is the first with a session in its snapshots that says since when its sentence stands.
- `0.17.0`: written on 2026-12-28 by the published `brigade-server_0.17.0_darwin_arm64` of the release `server-v0.17.0`
  (commit `76d8aa79`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 80 entries and three snapshots of format 5. On the feed: recordings 10 to 12 of thirteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 142880.
  It is the first with `person.awaited`, the id that somebody waits with until the team's owner has said who they are.
- `0.18.0`: written on 2026-12-28 by the published `brigade-server_0.18.0_darwin_arm64` of the release `server-v0.18.0`
  (commit `f4be81b4`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 89 entries and three snapshots of format 5. On the feed: recordings 11 to 13 of fourteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 150240.
  It is the first with whom the team's owner is asked about somebody who waits (`asked`), and with somebody of whom the owner said that they are new (`known`).
- `0.19.0`: written on 2026-12-28 by the published `brigade-server_0.19.0_darwin_arm64` of the release `server-v0.19.0`
  (commit `99356819`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 96 entries and three snapshots of format 5. On the feed: recordings 12 to 14 of fifteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 158688.
  It is the first with a second account that signed in from somebody's own computer, and waits for the team's owner.
- `0.74.0`: written on 2026-12-29 by the published `brigade-server_0.74.0_darwin_arm64` of the release `v0.74.0`
  (commit `ca592f88`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by one run of the writer. On the
  file log, 96 entries and three snapshots of format 5. On the feed: recordings 12 to 14 of fifteen with the last live,
  in the format of Cavalry at `d265af82` and with its 1 MiB terms, three snapshots, and the feed's end at position 158688.
  It is the first of a release that carries the plugin, the server and the app under one number.
- `0.75.0`: written on 2026-12-30 by the published `brigade-server_0.75.0_darwin_arm64` of the release `v0.75.0`
  (commit `f484393c`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by `scripts/release-stored.sh`. On the
  file log, 103 entries and 3 snapshots of format 5. On the feed: recordings 13 to 15, counted from 0, with the last live,
  and the feed's end at position 160896.
- `0.76.0`: written on 2026-12-31 by the published `brigade-server_0.76.0_darwin_arm64` of the release `v0.76.0`
  (commit `22a36a46`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by `scripts/release-stored.sh`. On the
  file log, 111 entries and 3 snapshots of format 5. On the feed: recordings 14 to 16, counted from 0, with the last live,
  and the feed's end at position 193120.
- `0.77.0`: written on 2026-12-31 by the published `brigade-server_0.77.0_darwin_arm64` of the release `v0.77.0`
  (commit `9bae0f99`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by `scripts/release-stored.sh`. On the
  file log, 111 entries and 3 snapshots of format 5. On the feed: recordings 14 to 16, counted from 0, with the last live,
  and the feed's end at position 193120.
- `0.78.0`: written on 2027-01-01 by the published `brigade-server_0.78.0_darwin_arm64` of the release `v0.78.0`
  (commit `21fdf265`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by `scripts/release-stored.sh`. On the
  file log, 111 entries and 3 snapshots of format 5. On the feed: recordings 14 to 16, counted from 0, with the last live,
  and the feed's end at position 193120.
- `0.79.0`: written on 2027-01-02 by the published `brigade-server_0.79.0_darwin_arm64` of the release `v0.79.0`
  (commit `ef08c10c`), whose sha256 is its line of `checksums.txt`, on macOS, arm64, by `scripts/release-stored.sh`. On the
  file log, 111 entries and 3 snapshots of format 5. On the feed: recordings 14 to 16, counted from 0, with the last live,
  and the feed's end at position 193120.
