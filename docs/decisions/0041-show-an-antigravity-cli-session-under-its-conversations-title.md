# 0041. Show an Antigravity CLI session under its conversation's title

- **Status:** Accepted; superseded in part by 0117
- **Date:** 2026-11-28
- **Supersedes:** none

## Context

The roster (`brigade sessions`) showed an Antigravity CLI (`agy`) session under the base name of its folder, for
example "brigade". A name given with agy's `/rename` did not show. The cause: the host table gave Antigravity CLI
no history, so neither the hook nor the watcher read a title (work item 544, found on 2026-11-28 with agy 1.5.19
and Brigade 0.62.0).

agy keeps one small text file for each conversation, `annotations/<conversation id>.pbtxt` under
`~/.gemini/antigravity-cli`, or under `ANTIGRAVITY_APP_DATA_DIR` when that is set. The file is one protobuf text
line, `title:"<title>"`. agy writes its generated title there, and `/rename` replaces it. The file holds no mark
that tells a generated title from a name a person gave.

A change to what `docs/security.md` argues needs an ADR ([conventions.md](../agent/repository/conventions.md),
"Decisions"). Commit 5bb80ddf added a sentence to its section 22 and had none.

## Decision

1. The display name of an Antigravity CLI session is its conversation's title: agy's generated title, or the
   name `/rename` gave. With no title, it is the base name of the folder, as before.
2. Brigade reads that title from one file only, `annotations/<conversation id>.pbtxt`, under an absolute
   `ANTIGRAVITY_APP_DATA_DIR`, else under `~/.gemini/antigravity-cli`. It reads the top-level `title` field and
   nothing else, from a file of at most 64 KiB, for a conversation id that is a lowercase UUID. The name goes
   through the roster's sanitizer and is cut at 64 characters. No other file of agy's is read.
3. The start hook, the prompt hook and the watcher's heartbeat read it, so a `/rename` shows on the roster within
   one heartbeat, with no prompt. A file that goes away leaves the last title.
4. A generated title can show the team the topic of the session's first prompt. This is accepted, as it is for
   Grok Build's generated title (`internal/harness/watch/grokname.go`). The sentence in `docs/security.md`
   section 22 says so in its terms, and stays as commit 5bb80ddf wrote it.

## Alternatives considered

- **Show only a name given with `/rename`.** No topic of a first prompt would reach the team. It lost: the file
  holds the same field for both, so Brigade cannot tell them apart without a second source of agy's.
- **Read the title from agy's conversation store** (`conversation_summaries.db`, SQLite) or its logs. It lost:
  those hold much more of the conversation than its title, and SQLite needs a module that is not in
  `docs/allowed-deps.txt`.
- **Keep the folder's name.** It lost: teammates cannot tell two agy sessions of one member in one repository
  apart, and `/rename` has no effect on the roster.

## Evidence

- The annotation files of agy 1.5.19 on Frank's machine, 2026-11-28: one line each, 30 to 43 bytes; the file of
  a conversation changed at its `/rename` (`docs/research/host-session-facts.md`, section Antigravity CLI).
- The live proof of 2026-11-28 with the dev build and Frank's agy session: after a prompt the roster showed the
  conversation's title, and after `/rename agy-544-proof` it showed the new name in less than a minute, with no
  prompt.
- The tests in `internal/harness/watch/agytitle_test.go` and `TestAntigravityRegistersUnderTheConversationsTitle`.

## Consequences

- A member who does not want the topic of a first prompt on the roster gives the session a name with `/rename`.
  `brigade rename` does not work in an agy session.
- Brigade now depends on the path and the form of one agy file. A release of agy that moves it or changes it
  takes the roster back to the folder's name, with no error. Revisit this when agy gives its hooks the title, or
  when that file changes.

## References

Work item 544, with the owner's ruling of 2026-11-28 in its comment of that day; commit 5bb80ddf;
`docs/security.md` section 22; work item 532 and ADR 0039.
