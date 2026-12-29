# Host session facts (card 117)

Schema inspection: 2026-10-18. All local inspection was read-only: field names, discriminator values, version
numbers and identity-equality checks only. No conversation, credentials or real session records were copied or
changed. The fixtures in `internal/harness/watch/testdata/hostfacts/` use invented IDs, titles and counts in the
shapes below. No new shipped dependency is needed; the SQLite indexes are not opened by Brigade.

## Codex CLI

Installed records from **0.163.0** have `history_mode: "paginated"`, yet still carry the ordinary JSONL rollout
envelope in `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<timestamp>-<thread-id>.jsonl`. `CODEX_HOME` defaults to
`$HOME/.codex`; the hook already forwards an absolute `CODEX_HOME` to its watcher. A relative override disables
this reader, rather than accidentally reading another installation.

Measured fields:

- `session_meta.payload.id` equals the native thread ID. `payload.session_id` is a separate connection identity
  and must not be used for this lookup. This header binds the file to the thread before any usage is accepted.
- `$CODEX_HOME/session_index.jsonl` contains `id`, `thread_name`, `updated_at`. The last complete matching entry
  supplies the name, including renames. Names and working directories are never lookup keys.
- `event_msg.payload.type: "token_count"` has `info.last_token_usage.input_tokens`, `cached_input_tokens`,
  `cache_write_input_tokens`, `output_tokens`, `reasoning_output_tokens`, `total_tokens`, alongside
  `info.total_token_usage` and `model_context_window`. The latest **input_tokens** supplies occupancy, matching
  Brigade's existing convention of reporting the last request's input context. Cache hits are already included;
  output, cumulative totals and the window capacity are not added.
- The same installed files also contain `token_usage_record` with `usage`, `turn_token_usage`, and
  `thread_token_usage`. These accounting records are deliberately ignored: the observed `token_count` event
  provides the context fact without interpreting cumulative billing counters.

This works for classic rollouts and the observed paginated mode because both have the same event envelope;
the extra `ordinal` field is irrelevant. It does **not** claim to decode an alternative page-only, database-only,
compressed or future history format without these files. A missing title index leaves the starting name;
missing usage leaves context unknown. No app-server or CLI process is started to obtain metadata.

## Muse Code

Installed **1.4.8-R6256.1** binary SHA-256:
`94ea8fd1c73664c22e5c6157d8706945b667b11bd1c7c51691811e79f17dfcf1`.
Local logs included 0.2.1 and 1.4.8 session metadata. The data directory contains `session-index.db` (SQLite),
but the authoritative session journal is also present at
`$HOME/.local/share/muse/sessions/YYYY/MM/DD/<session-id>/session.jsonl`.

Measured JSONL envelope: `schema_version`, `id`, `stream: {kind, id}`, `sequence`, `recorded_at`, `record_type`,
`durability`, `causation_id`, `payload_type`, `payload_schema_version`, `payload`. In all inspected session
envelopes, `stream.kind` was `session` and `stream.id` equalled the enclosing session-directory UUID. The reader
requires both on **every** record. Subagent directories are never searched.

- Observed `session.name.changed` payload: `authority_id`, `operation_id`, `session_id`, `previous_name`,
  `new_name`, `source`. The payload's session ID is checked too. Both automatically assigned names and host
  renames use this event; command-intake requests and generated descriptions are not treated as applied names.
- Observed `run.model.configured` payload: `kind: "run_model"`, `record.run_stream: {kind, id}`,
  `record.provider_id`, `record.model_id`, and other model-display metadata.
- Observed `runtime.session` payload: `kind: "run"`, `run_id`, `event: {kind, ...}`,
  `source_run_record_id`, `source_run_record_sequence`.
- The installed binary's serialized enum/struct descriptors identify `model_completed` with `usage`,
  `duration_ms`, `finish_reason`, `model`; its `Usage` has `input_tokens`, `output_tokens`, `cached_tokens`,
  `cache_write_tokens`, `cache_read_tokens`, `reasoning_tokens`, `prompt_tokens`. The local sample sessions had
  no successful provider completion, so the **usage fixture combines this binary schema evidence with the
  observed session/run envelope**, rather than claiming a live captured usage record.

Meta's [token-usage schema](https://meta-models.github.io/muse-code-sdk/next/generated/msp/types/sessiontokenusageparams/)
distinguishes counted-once prompt tokens from cumulative session totals and child usage.
Its [context-usage schema](https://meta-models.github.io/muse-code-sdk/next/generated/msp/types/sessioncontextusageparams/)
describes a prompt-plus-output occupancy floor; Brigade consistently reports the **input context** as it does
for Claude Code. The reader uses explicit `prompt_tokens`; for older/null prompt counts it uses `input_tokens`
only when the same run's `run.model.configured` identifies the native `meta` provider, whose input includes
cache hits. Unknown provider conventions remain unknown. Child rollups, reviewer completions, CPU telemetry,
and cumulative usage are never context. Model display continues to come from the hook-written map.

Muse clears `XDG_*` from plugin hooks (card 88), so the watcher has no reliable original `XDG_DATA_HOME` to
follow. It uses HOME only and ignores inherited XDG values. A host launched with a separate data directory is
unsupported by this reader. The stored `retained_frame: "session_permission_transaction"` wraps permission
records; the reader ignores it, as it contains neither fact. A future storage format that wraps these facts
would need separate evidence and support. The read-only inspection did not rename or run a real Muse session;
live host-to-roster verification remains an owner release check.

## Grok Build

Measured 2026-10-23 on Grok Build 1.0.67. A session's own metadata file is
`$GROK_HOME/sessions/<encoded-cwd>/<session-id>/summary.json`. `GROK_HOME` defaults to
`$HOME/.grok`. A relative `GROK_HOME` disables the read. The group directory name is the
launch working directory with every byte outside RFC 3986 unreserved percent-encoded in
uppercase hex, so `/` is `%2F`. That spelling is the hook document's `cwd` before symlink
resolution. Every document measured reported the launch directory there; a document whose
`cwd` were a strict subdirectory of it would derive a group that does not exist, and the
name would simply stay `grok` — no other directory is tried and no path is
guessed. `generated_title` is the title `/resume` shows, including one set with
`/rename`. `info.id` must equal the native session id; a different id is not this session.
`title_is_manual`, the recap and the summary are not names. `current_model_id` is the
model in use. It is sanitized with the same rules as every other roster model.

When the encoded name would exceed 255 bytes, Grok uses a slug plus a hash and writes the
original path in a `.cwd` file in the group. The reader matches that file and does not
reimplement the hash. Two groups claiming the same path yield no name. No other file under
the session is opened. The summary is read only up to 1 MiB and `.cwd` only up to 4096
bytes. The sanitized title and, when present, the sanitized `current_model_id` leave
the reader. Context stays blank. Chat history is not opened.

## Antigravity CLI

Measured 2026-11-28 on agy 1.5.19 (work item 544). Each conversation has one file
`$HOME/.gemini/antigravity-cli/annotations/<conversation-id>.pbtxt`, in protobuf text format, with one field:
`title:"<title>"`. It holds the title agy generates after the first turn, and the name that agy's `/rename`
gives, which replaces it. Seven files measured were 30 to 43 bytes. The agent's shell has `ANTIGRAVITY_APP_DATA_DIR`, which names
this directory; an absolute value is taken, and HOME's `.gemini/antigravity-cli` otherwise (a hook is given no
such variable, measured on agy 1.5.18). The conversation id must be a lowercase UUID, as every agy id
measured is; it is the hook's `ANTIGRAVITY_CONVERSATION_ID`. The reader takes only the top-level `title` field,
as one double-quoted string with text format's escapes, and reads the file only up to 64 KiB. The sanitized
title leaves the reader; with none, the session keeps the name it registered with, the base name of its folder.
agy also keeps the title in `conversation_summaries.db` (SQLite), which Brigade does not open. The conversation
stores (`conversations/<id>.db`) and `history.jsonl` are not opened.

Measured 2026-12-29 on the 77 transcripts that agy wrote on one macOS machine from August to December 2026, the last with
1.6.4 (work item 534; record types, field names and counts only). Each conversation has one JSON Lines file,
`brain/<conversation-id>/.system_generated/logs/transcript.jsonl` in the same directory. A `PLANNER_RESPONSE` record is
one answer of the model. It carries `input_tokens`, `cache_read_tokens` and `output_tokens` at its top level, always the
three together: 1,424 records had them, and 85 had none, most of them from August 2026. A later agy left them out too in
one conversation of 2026-12-12, for a reason not known.

- **`input_tokens` leaves out the cached part**, unlike Codex's. In one conversation the counts went from 2,313 new and
  243,980 cached to 247,109 new and none cached when the cache had expired. So the context in use is
  `input_tokens + cache_read_tokens` of the last response that has both.
- **A `CHECKPOINT` record has counts as well**, those of the call that compacted the conversation (five in all, 137,061 to
  536,520 tokens). The next response had 21,539 to 42,495. The reader ignores the checkpoint, so the roster shows the
  smaller number from that response on.
- The longest line was 12,949 bytes and the largest file 1,551,561 bytes, both far inside the bounds below.

The two counts are the only values taken. The transcript names the model too; the roster's model still comes from the
hook. `transcript_full.jsonl` and the `chunks/` folder beside it are not opened.

## Bounds and failure behaviour

The watcher reads these files immediately before each heartbeat. Grok's `summary.json` is the one file the hook
also reads, once per registration, so a roster row carries its name before the first heartbeat (card 132);
nothing else described here is read outside the watcher. A discovered path is cached, for Codex, Muse and Grok, and
dropped on a failed open so the next poll rediscovers it. Codex and Muse discovery visits at most 8,192
directory entries under exactly the three date levels, newest names first, without following directory symlinks
or searching subagent trees; Grok's long-cwd discovery spends that same budget on the single `sessions` level
and takes a group only when exactly one `.cwd` claims the path. Very large trees beyond that budget may remain
undiscovered. Native IDs must be complete UUIDs, never prefixes, names or working-directory guesses.

Each changed journal reads at most its first 1 MiB and last 8 MiB (Antigravity's transcript its last 8 MiB only); the title index reads its last 8 MiB. Files
unchanged in identity, size and modification time are not reparsed. Lines over 1 MiB and partial boundary lines
are skipped; malformed lines do not stop later records. Facts older than these windows can be unavailable on a
fresh watcher. A live rename appended in the supported shape arrives on the next heartbeat. Missing files keep
last known facts; truncation/replacement resets journal facts. Changing host, root, native ID or — for Grok —
launch working directory clears the cache.

Every poll opens the configured host directory and checks its identity against the first successful poll.
Replacing that root (including through a changed ancestor) keeps the last known facts until the original root
returns or the watcher restarts; cache invalidation never adopts the replacement. Configured parent paths may
use system aliases such as macOS `/var`; the configured directory itself must not be a symlink. Discovery,
cached journals and the title index all open each child component relative to an opened directory descriptor,
with no-follow enforced by the open itself. Directory replacement cannot redirect a checked path through a
symlink between checking and opening it. Leaves must be regular files, with nonblocking opens so a FIFO cannot
stall a heartbeat. All descriptors close after each poll; discovery and byte limits remain the same.

JSON remains lenient on duplicate members and
invalid Unicode, matching the Claude transcript reader. Negative/non-integer counters are rejected, integer
overflow saturates, and counts beyond the wire's safe range are omitted so lease renewal still works. Names use
the existing name sanitiser. No raw file bytes, paths, native IDs, timestamps, provider usage detail or filesystem
errors are logged or sent. Only the sanitised roster name, Grok's sanitised model id and the derived token
count leave the reader. Codex and Muse models still come from the hook-written map. The Claude transcript
reader is unchanged (T10, U-22).
