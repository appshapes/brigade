# 0110. Test each change with the last release on the other side

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

A customer runs the server, and its members update their own plugins. The two are never updated on one day, and from 0.74.0 on they
carry one version number (work item 740), which makes a difference between them look like a fault. Until now every test of a team on
a server ran both sides of one commit. An assessment on 2026-12-29 ran old against new by hand, and found nothing lost, but nothing
kept it so.

A session asks a server what it can do and never which version it is. So the risk is a change that works with its own other half and
not with the one a customer has.

## Decision

- On every push, CI's `server` job runs the end-to-end tests of a team on a server twice more: this commit's plugin on the last released
  server, and the last released plugin, by its own tests from its tag, on this commit's server. `scripts/ci/versions-apart.sh` does it.
- A test of something that only the next server has says so with `needsServer`, and is left out of the first pair until that server is
  released. Nothing is left out of the second pair.
- No program refuses or warns because the two versions differ. `brigade whoami` and the board's app say the server's version, for a person.

## Alternatives considered

- **A run by hand before each release.** It finds a break after the commits that made it, and depends on somebody remembering.
- **Every pair of released versions.** Each pair takes about a minute, and the job has a limit that a hung test must not reach.
- **A job of its own.** It would build the server and the plugin again, and change the ruleset of `master`.
- **A line in each session when the server is behind.** A server that is behind is no fault by itself, and the member who reads it cannot
  update it. What a command cannot do on such a server it says already.
- **Building the released server from its tag.** Compiling it takes more than the tests do. The published file is what a customer runs.

## Evidence

On 2026-12-29, on an 18-core Mac: this commit's plugin on the released server 0.19.0, 55 tests in 55 s; the released plugin 0.73.0 on this
commit's server, 55 tests in 48 s. By hand on the same day, today's plugin on 0.11.1: 52 of 55, the three others asking for what
0.15.0 and 0.17.0 brought. On CI's runner the server job took at most 10.5 minutes of its 15 (twelve green runs of 2026-12-28 and 29).
31 s of it were a second build of the same crates, which is gone.

## Consequences

A change that breaks a customer who has updated one side only is red on its own push. The job takes about two minutes longer and needs
GitHub's releases to answer. When the last released plugin has a test that is itself wrong, the second pair is red until the next
release, or until the script learns to leave that one out with its reason.

## References

Work items 741 and 740; `scripts/ci/versions-apart.sh`; `internal/harness/e2e/needs_server_test.go`; the page
[Keep the server](../project-owner/server/keep-the-server.md#a-server-and-plugins-of-different-versions).
