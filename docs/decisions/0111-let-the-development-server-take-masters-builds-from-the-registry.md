# 0111. Let the development server take master's builds from the registry

- **Status:** Accepted; superseded in part by 0113
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

Until now Brigade had no environment but production: `conventions.md` said that what is on `master` with CI green is
deployed, and the hosted server ran releases alone. On 2026-12-29 production's machines had no power, and nothing could
be released to them. The owner decided (`Brigade 92886a95`) that production stays on his own network and that the EC2
instance prepared for a move becomes Brigade's first server that is not production.

That server is to run each green commit of `master` with no step by a person. Something therefore has to get from
GitHub's runners to a machine that has no SSH, one open port and an AWS account behind it. ADR 0033 lets two jobs alone
hold GitHub's identity token (`id-token`), because a job with it can also get a token of the Claude GitHub App.

## Decision

The server fetches; nothing is pushed to it. `deploy-development.yml` starts when `ci.yml` ends green on a push to
`master`, builds the newest green commit and puts it under one tag of the public registry,
`ghcr.io/appshapes/brigade-server:development`. The server's machine looks at that tag each minute, checks the file
against its SHA-256, runs it as the server's own user, and goes back to the build before when it does not answer. It
says what became of it on its page `/build`, which the workflow reads. GitHub holds no key and no role for the machine or
its AWS account.

A build of `master` calls itself `<version>-dev+<commit>`, where a release says its version, and the machine takes no
build that calls itself anything else.

The run is red when the commit does not build, when the server went back from it, and when the registry refuses the
workflow. The registry or the server not answering is a warning.

The development server has made-up teams and people alone, secrets of its own and no copy of anything. Production is
updated on the owner's word alone.

## Alternatives considered

- **A job that sends a command through AWS, with GitHub's identity and a role.** Short-lived and with no stored key, but
  it needs `id-token` in a third job, against ADR 0033, and the only command AWS offers for such a machine runs as root:
  whoever changed the workflow would have the machine. It lost on both.
- **A stored AWS key in GitHub.** The same reach, and it does not end by itself.
- **A job of `ci.yml`.** The `master` ruleset names that file's jobs, and `ci.yml` runs for pull requests too.
- **Building on the machine.** It has 2 GB of memory and runs the server, and it would hold a toolchain. Not tried.
- **A package of its own in the registry.** A new package starts private and only a person can make it public. The tag's
  name, the version text and the image's description say that it is no release.
- **Deploying the commit whose CI run just ended.** Runs end in any order, so an older commit could replace a newer one.

## Evidence

On the instance, 2026-12-29: the registry answers without a sign-in. The follower was run against stand-ins for the
registry and systemd (`scripts/ci/deploy_development_test.go`): a build taken, a broken one gone back from, a run cut off
after the swap, a release refused, a registry that does not answer. A release's Linux build took 2 min 24 s on GitHub's
runner (run 52372460292).

## Consequences

Whoever can write to the repository's packages can have a program run on the development server, as the server's own
user: not as root, but with that server's data and its secrets. The same people can write to `master`. Each build is public, as its source is.

The server restarts with every green push. A change to what the server writes on disk meets the data of the commit
before it, which production meets only at a release: such a red run is a finding. The files on the machine itself, in
`server/development/`, do not follow by themselves.

We would look at this again if the development server had to hold anything worth keeping, or if a second one were wanted.

## References

Work item 737; the decision `Brigade 92886a95`; ADRs 0033 and 0043; `docs/agent/repository/conventions.md`, "The
development server"; `docs/developer/build-and-test/development-server.md`.
