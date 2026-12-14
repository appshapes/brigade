# 0050. Keep the fixer's Claude App token at pull requests: write

- **Status:** Accepted
- **Date:** 2026-12-14
- **Supersedes:** 0049, in part: the line `pull_requests: read` and the reasons it rested on

## Context

ADR 0049 asked for the fixer's Claude App token with `actions: read`, `contents: read` and `pull_requests: read`, leaving only issues at write. It took `pull_requests: read` on two grounds:
- the fixer's comments are issue comments, which `issues: write` allows;
- a token that cannot write pull requests cannot approve one, and `auto-merge.yml` merges on any approval by `claude[bot]` of the head.

The first ground was reasoned, not measured. On work item 450's proof pull request (#139), the first call to the fixer under that wish failed before its session began. The action's own tracking comment, `POST /repos/appshapes/brigade/issues/139/comments`, was answered 403, "Resource not accessible by integration" (run 49204289826). For this token, a comment on a pull request needs pull requests at write.

## Decision

The fixer's step asks the exchange for the App's token with these two lines:

```yaml
additional_permissions: |
  actions: read
  contents: read
```

- `contents: read` stays, as ADR 0049 decided: nothing the fixer does through `gh` writes contents.
- `pull_requests: read` goes: the fixer's comments on a pull request need pull requests at write, so the action's own wish, write, stands.
- So the token can approve a pull request as `claude[bot]`, which is the approval `auto-merge.yml` waits for. How `auto-merge.yml` tells the reviewer's approval from another is the owner's to decide.
- `scripts/ci/agent_token_test.go` holds the two lines.

## Alternatives considered

- **Keep `pull_requests: read`.** Lost: the fixer cannot comment on a pull request, and so cannot run at all (run 49204289826).
- **Go back to `actions: read` alone.** Lost: `contents: read` is what work item 450 asked for first, and nothing showed it in the way.
- **Close the approval path in `auto-merge.yml`.** Not decided here: it changes how merges are authorised, which is the owner's.

## Evidence

- Run 49204289826, 2026-12-14, pull request #139: with `pull_requests: read`, the tracking comment was refused 403, "Resource not accessible by integration"; the step failed before a session began.
- That the App's token at pull requests write approves a pull request as `claude[bot]` is what the reviewer's own approvals do with the same App's token (ADR 0033).
- Not measured: whether putting a label on a pull request needs pull requests at write for this token. ADR 0049 reasoned that it needs issues only, by the same reading that failed for comments. With pull requests at write the question no longer bears on what the token can do.
- `master-pr-checks`, the ruleset of `master`, read through the API on 2026-12-14: one rule, the five required status checks (`fast`, `lint`, `supabase`, `e2e`, `server`), no required review, and the repository's admin role as its one bypass. What stands between a change and `master`, for a token that can write contents or arm `auto-merge.yml`, is those checks.

## Consequences

- The fixer's `gh` cannot write contents, as ADR 0049 has it. It can comment, label and approve a pull request as `claude[bot]`.
- That approval path is the one ADR 0049 set out to close and does not close. It is one case of a reach the owner has accepted since ADR 0033: the fixer's agent also reaches the job's own token, which writes contents, and `master` asks only for the required checks.
- ADR 0049's statements that the fixer's comments are issue comments, that its token cannot approve a pull request, and its paragraph on labels rest on the reading this run disproved. This ADR replaces them.
- Revisit if the owner changes how `auto-merge.yml` authorises a merge, or if a later action posts its comments in a way that needs only issues.

## References

Work item 450; ADRs 0049 and 0033; pull request #139 and run 49204289826; `.github/workflows/claude.yml` and `.github/workflows/auto-merge.yml`; `scripts/ci/agent_token_test.go`.
