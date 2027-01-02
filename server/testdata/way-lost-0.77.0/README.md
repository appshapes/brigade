# What 0.77.0 left of a team with a space of Jira

`data/` is a server's data directory that was made by the build of work item 895, then run by the released server 0.77.0, which went back to it, and stopped. `team` has the team's id. 0.77.0 does not know how a space of Jira is read, so its snapshot does not have it. The test `a_space_whose_way_of_reading_was_lost_stands_still_until_its_owner_brings_it_again` in `crates/brigade-server/src/app/follower/tests/jira.rs` starts on a copy of it.

Nothing here is anyone's secret. The record key is the tests' own, as in [`../stored`](../stored/README.md). The space and the people in it are the made-up ones of the tests' Jira, and the log holds hashes, and no credential.

It is never changed. It was written on 2027-01-01 by the published `brigade-server_0.77.0_darwin_arm64` of the release `v0.77.0`, with this command in `server/`:

```sh
BRIGADE_RELEASED_SERVER=<the binary of 0.77.0> BRIGADE_WAY_LOST_OUT=<a place where nothing is yet> \
  cargo test --locked -p brigade-server --bin brigade-server write_what_0_77_0_leaves -- --ignored
```
