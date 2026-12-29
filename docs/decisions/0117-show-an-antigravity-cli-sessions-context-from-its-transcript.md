# 0117. Show an Antigravity CLI session's context from its transcript

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** ADR 0041, in part: its Decision point 2's sentence "No other file of agy's is read."

## Context

The roster (`brigade sessions`) shows how many tokens of context a session has in use, so that a teammate sees how full
it is. For an Antigravity CLI (`agy`) session that column was blank. agy's hooks give the model and no token count.

agy writes the counts of each model response to the conversation's transcript, a file of JSON lines. ADR 0041 and
section 22 of `docs/security.md` said that Brigade reads one file of agy's, the one with the title, and no other.

The owner ruled on 2026-11-27 that Brigade keeps no usage, cost or time (ADR 0040). Work item 534 was then rewritten to
what stays Brigade's: the context in use on the roster, read from the transcript, with nothing else read from it and
nothing of it kept on disk.

## Decision

1. The watcher reads `brain/<conversation id>/.system_generated/logs/transcript.jsonl`, in the directory where it reads
   the title, before each heartbeat in which the file changed. It reads at most the last 8 MiB.
2. The context in use is `input_tokens + cache_read_tokens` of the last `PLANNER_RESPONSE` record that has both. Every
   other record and every other member is ignored, `CHECKPOINT` records and the model's name among them.
3. That one number goes to the team with the heartbeat, as for a Claude Code session. Nothing of the transcript is
   written to disk or to a log.
4. The hooks do not read the transcript. They read the title alone, because a hook has seconds.

## Alternatives considered

- **Take the path from the hook's `transcriptPath`.** It lost: the path follows from the conversation's id, which the
  watcher has, and every other host's record is found by its id as well. A path from a document would need checks of its
  own.
- **Take `input_tokens` alone, as for Codex CLI.** It lost: agy leaves the cached part out of it, so a session with
  246,000 tokens in use would show 2,300.
- **Count a `CHECKPOINT` record too.** It lost: its counts are those of the call that compacted the conversation, and
  the conversation is much smaller after it.
- **Leave the column blank.** It lost: the counts are on the member's machine, and a teammate cannot tell a blank from a
  session that has not started.

## Evidence

- 77 transcripts that agy wrote on one macOS machine from August to December 2026, the last with 1.6.4, read on 2026-12-29: 1,424 responses with the counts, 85 without,
  and five checkpoints ([Host session facts](../research/host-session-facts.md#antigravity-cli)).
- A live agy 1.6.4 conversation on a local team, 2026-12-29: after its first response the transcript had 16,600 new and 0
  cached tokens and the roster 16,600; after the second, 2,348 and 14,545, and the roster 16,893.
- The tests in `internal/harness/watch/agycontext_test.go` and `TestHeartbeatCarriesAntigravityFacts`.

## Consequences

- Teammates see how full an Antigravity CLI session's context is. After a compaction the number stays until the next
  response.
- Brigade depends on the path and the form of a second file of agy's. A release of agy that changes them leaves the
  column blank or at its last value, with no error.
- Tokens per work item for agy stay outside Brigade; they are Tally's (work item 538).

## References

Work items 534, 531 and 538; ADRs 0040 and 0041; `docs/security.md`, section 22.
