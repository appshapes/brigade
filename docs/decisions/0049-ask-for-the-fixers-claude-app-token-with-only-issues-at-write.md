# 0049. Ask for the fixer's Claude App token with only issues at write

- **Status:** Accepted; superseded in part by 0050
- **Date:** 2026-12-14
- **Supersedes:** 0033, in part: the fixer's wish

## Context

The fixer, `claude.yml`'s `agent` job, holds two tokens of GitHub's (ADR 0033):

- **The Claude App's token**, which the action mints from the job's identity. Its wish was `actions: read` alone, laid over the action's own wish of `contents`, `pull_requests` and `issues` at write. So its `gh` could write contents and pull requests.
- **The job's own token**, which the checkout keeps for git. The agent's `git push` goes with it: on pull request #130 the push was refused as `github-actions[bot]` while the job had `contents: read` (run 45502056649), and went through at `contents: write` (run 45507085498).

ADR 0033 left to the owner whether the fixer needs the App's token at write. Work item 450 asks for it at read-only contents, with pull requests and issues as its comments need, if nothing the fixer does through `gh` writes contents.

What the fixer does through that token, read on 2026-12-14 in `claude.yml`, `.claude/agents/developer.md`, the action at its pin and the logs of runs 45502056649 and 45507085498 (the logs of its earlier runs were kept for seven days and are gone):
- It pushes with git, through the action's `git-push.sh`, which presents the checkout's credential.
- It comments: the action's tracking comment through `mcp__github_comment__update_claude_comment`, and `gh pr comment` where `developer.md` asks for a report. Both are issue comments.
- Its other `gh` calls read.
- It creates no branch through the API, since every event that starts it is a pull request's, and it makes no commit through the API (`use_commit_signing` is not set).

`auto-merge.yml` merges with the owner's token when a review by `claude[bot]` approves the current head of a pull request labelled `auto-merge`. It does not tell the reviewer's approval from another approval by `claude[bot]`, and the fixer's token was `claude[bot]`'s with pull requests at write, so the fixer could approve. Found by the review of this change on 2026-12-14.

A fixer called by a comment on 2026-11-24 ended in a session error, `is_error: true` with `permission_denials_count: 1` (run 45506515840). `show_full_output: false` kept the denied tool's name out of the log, and the run kept no artifact.

## Decision

The fixer's step asks the exchange for the App's token with nothing at write but issues:

```yaml
additional_permissions: |
  actions: read
  contents: read
  pull_requests: read
```

- `contents: read`, because nothing the fixer does through `gh` writes contents: its push goes with the job's own token.
- `pull_requests: read`, because its comments are issue comments, and a token that cannot write pull requests cannot approve one for `auto-merge.yml`.
- `issues` stays at the action's write, for the comments. `actions: read` stays, for its own run's logs.
- The key is spelt as the action spells it, `pull_requests`: the action merges the wish's lines into its own by key, so `pull-requests` would be a key of its own and the write would stand.
- The job's own `contents: write` stays: it is what the fixer pushes with, and nothing is raised.
- `scripts/ci/agent_token_test.go` holds the three lines of the wish and fails on each one dropped or misspelt.

After the agent step, a step of the job prints the names of the tools the session was denied, and nothing else, from the action's execution file:
- the count, then at most 20 names, each cut to the characters a tool's name has and to 80 of them;
- never an input;
- it runs when the agent step failed too, never changes the job's outcome, holds no token or secret, and uploads nothing.

Its script is written in the workflow, so a pull request's checkout cannot change it. `scripts/ci/denied_tools_test.go` runs it against made-up execution files.

## Alternatives considered

- **Leave the wish as it was.** Lost: the agent's `gh` would keep a token that can write contents and approve a pull request, which nothing it does needs.
- **Lower contents only.** Lost: the fixer's token could still approve a pull request as `claude[bot]`, which `auto-merge.yml` takes for the reviewer's approval.
- **Deny `gh pr review` in the fixer's settings.** Lost: a permission pattern matches the command's text, and `gh api` reaches the same endpoint.
- **Have `auto-merge.yml` accept only the reviewer's approval.** Not decided here: it changes how merges are authorised, which is the owner's.
- **A checkout that keeps no credential (`persist-credentials: false`).** Git would then push with the App's token, and the job's own token could be read-only. Not chosen here:
  - it changes who pushes, so GitHub's handling of the runs that push raises, `allowed_bots`, the reviewer's run on the new head and `approve-fixer-runs` would all have to be seen again;
  - the App's token would have to write contents, which is the reach this decision takes from the agent's `gh`;
  - work item 450 says to build it only if it is better and the owner agrees. Its comparison is on that work item for him.
- **Upload the execution file, or print the whole denial.** Lost: the run log is public, and a denial's input is the agent's command or file content.

## Evidence

- Measured before, on 2026-11-24, in run 45476572377 of work item 438's throwaway workflow:
  - a token minted with no wish writes contents, pull requests and issues on this repository alone;
  - a token minted with the reviewer's wish, `contents: read` and `issues: read`, had a push refused for the permission (403), could still write a pull request, and had nothing of Actions.
  - So the exchange honours a wish at read.
- The fixer's own wish is new. What its token answers to a contents write and to an approval, and whether its comments still go through, is measured on work item 450's proof pull request and recorded in the workflow's header and the execution log.
- The fixer's push and the runs it raises: pull request #130 (runs 45502056649 and 45507085498, ADR 0033).
- The session error: run 45506515840, 9 turns in 18 s, `permission_denials_count: 1`, with no name in the log and no artifact.
- How the action builds the wish: `parseAdditionalPermissions` in `src/github/token.ts` at the pinned commit, whose defaults are `contents`, `pull_requests` and `issues` at write.

## Consequences

- The fixer's `gh` cannot write contents, so it cannot merge through the API or commit through it. It must push with git, as `developer.md` already says.
- It cannot approve a pull request, so an approval that arms `auto-merge.yml` is not the fixer's.
- What this does not close (reasoned from GitHub's permissions, not measured):
  - with issues at write, the token can still put a label on a pull request, the `auto-merge` label included, since labels belong to the issue API;
  - the reviewer's approval of that head is still what arms the merge, so the reviewer reads the change;
  - what is lost is that the label is the opener's choice alone.
- The fixer's agent still reaches one token that writes contents: the job's own token, in the checkout's git configuration. Its push needs it. Taking it away is the other route above, the owner's to decide.
- A session that is denied a tool says which in the public log, by name only, so the next session error has its cause written down.
- Revisit:
  - if the exchange stops honouring a wish, since the reviewer and the fixer would then both hold write;
  - if the action comes to need pull requests at write on a pull request's event, for a reply in a review thread for instance;
  - if the owner changes how `auto-merge.yml` authorises a merge, or chooses the checkout without a credential.

## References

Work items 450 and 438; ADR 0033; `.github/workflows/claude.yml` and `.github/workflows/auto-merge.yml`; `scripts/ci/agent_token_test.go` and `scripts/ci/denied_tools_test.go`; `docs/agent/repository/automation.md`, the bullet "An agent's token".
