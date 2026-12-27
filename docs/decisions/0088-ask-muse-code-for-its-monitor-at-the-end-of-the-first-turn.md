# 0088. Ask Muse Code for its monitor at the end of the first turn

- **Status:** Accepted
- **Date:** 2026-12-27
- **Supersedes:** none

## Context

A team message reaches a Muse Code session through a monitor that the model arms on `brigade inbox follow`.
Brigade's session-start line asks for it. That line is context, and the model often answers the person's prompt and
leaves it: in 1 of 4 new sessions on Muse Code 1.5.5 the monitor was armed. Without it no message arrives.

The owner asked on 2026-12-27 that an idle session wakes in every harness (work item 679).

## Decision

The Muse Code package has a fourth hook, `Stop`. At the end of the first turn it answers with a block whose reason asks
the model for the monitor, once for each Muse process, conversation and Brigade session. So a resumed session is asked
again. The model sees its own monitors and does nothing where one runs. The session-start line stays.

The hook asks only in a session that a person has open. It reads the arguments of the process that runs it, compares
them with the form that Muse Code 1.5.5 gives such a session (`serve --per-run-startup-input`), and neither logs nor
keeps them. Any other form is asked nothing. A session whose policy is `hold` or `refuse` is asked nothing either.

There is no option for the ask alone. `"team_inbound": "hold"` in `muse-options.json` turns off the messages and the
ask with them.

## Alternatives considered

- **A stronger session-start line, or the same line at each prompt.** Both are context beside the person's prompt, which
  is what the model leaves. A repeated line would also come back in sessions that have the monitor, because the
  follower may write nothing that a hook could look for.
- **The ask in every session.** Under `muse exec` the answer to the ask takes the place of the answer that the run
  prints, so a script gets the wrong text.
- **The kernel's process names in place of the arguments.** They need no new helper: an open session's process has a Muse
  process as its parent. So does a `muse exec` that a Muse session starts, and that is a case that matters.

## Evidence

[The report](../experiments/idle-wake-on-the-latest-versions.md), section 3, measured on 2026-12-27 on macOS arm64. Without
the hook 1 of 4 new sessions armed its monitor. With it 9 of 9 did, 4 of them with a probe and 5 with Brigade's own answer.
Three of three resumed sessions did, once the text said that a monitor of an earlier run has ended. All eight sessions with
a monitor that Brigade's answer brought woke when idle. The hook of an installed release is not measured.

## Consequences

- The first turn of a Muse Code session has a short second part, which costs a model call.
- A teammate's message starts a turn in an idle Muse Code session more often than before, with nobody at the prompt.
  What that turn may do is still Muse's own approval policy, as `docs/security.md`, section 15, says.
- A member approves four hooks where there were three.
- When a later Muse Code starts its sessions in another form, the ask stops and the session-start line is left alone
  again. The measurement of a new version has to look for that.
- Muse Code installs the package from `master`, so the hook reaches a member before the release that has its code. The
  wrapper stays silent while the package pins 0.68.0, whose binary would ask something else there.
- Linux is built and not measured.

## References

Work item 679. ADR 0085 (the waker of Antigravity CLI). `internal/harness/hook/dialect_muse.go`.
