# Brigade backend REST contract, version 1 (draft)

A server that implements this contract is a Brigade backend. Brigade's bundled `rest` adapter
(`brigade adapter rest`) speaks it, so an organisation that wants its own backend writes a server and no adapter.

**Status: version 1, frozen** with the first release of a server that implements it, `brigade-server` 0.1.0
(2026-11-12, work item 89). A change an existing server or adapter would fail is a new version of this page. A
change they both survive lands in one commit with the adapter, the stand-in server and the conformance run.

The contract is [BAP/1](protocol-v1.md) carried over HTTP. Section numbers below, such as 4.5.5, are that
document's. A command the adapter cannot answer from its own files becomes one request, the request body is the
command's input, and the response body is the command's result envelope. Every rule of BAP/1's section 4.5 that
names "the adapter" as an authority is the **server's** to keep: the server stamps identity, ids and time, checks
ownership and membership, enforces the limits and the quotas, and keeps the leases and the retention. The adapter
validates what it sends as a courtesy; a server never relies on it.

## 1. Transport

- **Base URL.** `https://<host>[:<port>][/<prefix>]`. `http://` is accepted by the adapter for a loopback host
  only (`127.0.0.1`, `::1`, `localhost`). Every endpoint is under `<base>/v1/`.
- **The server's certificate.** The adapter verifies it against the authorities its machine trusts. A team file
  may instead pin it: `"certificate": "sha256:<64 hex digits>"`, the SHA-256 of the server's own certificate as
  TLS sends it (DER). The adapter then accepts that certificate and no other, whoever signed it and whatever
  names and dates it carries, so a server needs no authority to be reached safely. A server that serves another
  certificate is `unavailable` with `details.reason` `certificate_mismatch`, before anything of a request is sent.
- **Requests.** `POST`, `Content-Type: application/json`, one JSON object of at most 1 MiB, but for one path whose
  cap is 8 MiB (§3d). A command with no input sends `{}`.
- **Connections.** A server may close the connection after any answer. It may keep it after an answer of
  `/v1/message/receive`, `/v1/board/push`, `/v1/board/changes`, `/v1/file/push` and `/v1/file/read`, and of no other path. A request sent on a kept
  connection just as the server closes it fails with no answer, and the client cannot tell whether it was carried
  out. So a client sends on a kept connection only what does no harm when it is made twice, such as those five, a
  heartbeat and an `ack`, and makes it again. A `/v1/message/send` without an `idempotency_key` goes on a new one.
- **Credential.** `Authorization: Bearer <credential>` on every request once the adapter holds one. A credential
  is an opaque string of 16 to 512 characters from `A-Z a-z 0-9 . _ ~ + / = -`, issued by the server (§3) and
  never shown again. A server stores a credential's hash, never the credential.
- **Responses.** `Content-Type: application/json`, and the body is always one BAP/1 result envelope (4.3):
  `{"ok": true, "protocol_version": "1", "result": {…}}` or `{"ok": false, "protocol_version": "1", "error":
  {…}}`. The error object is BAP/1's, with `retryable` always present and `retry_after_ms` on `rate_limited`.
  A message, a detail or a header never carries a secret, raw input or a credential.
- **Status.** The HTTP status follows the envelope:

  | Envelope | Status |
  | --- | --- |
  | `ok: true` | 200 |
  | `invalid_input` | 400 |
  | `unauthenticated` | 401 |
  | `unauthorized` | 403 |
  | `not_found` | 404 |
  | `conflict` | 409 |
  | `loop_detected` | 422 |
  | `rate_limited` | 429 |
  | `internal` | 500 |
  | `unavailable` | 503 |

  A server never answers `usage`, `config` or `protocol_mismatch`: those are the adapter's own.
- **What the adapter does with a response.** A body that is a valid envelope is the answer, whatever the status.
  Anything else is `unavailable` when the status is 5xx or the request failed in transport (refused, timed out,
  TLS), and `internal` otherwise.
- **Unknown members** of a request are ignored, with BAP/1's one exception: the forbidden members of a send
  (4.4.6) are refused. An unknown path is `not_found` with status 404.

## 2. Endpoints

`<session>` below is the value BAP/1 passes as `--session`, and `<team>` is the `team_ref` the adapter's profile is
bound to (4.5.6: every command operates within the profile's team). Results are the shapes of BAP/1's section 4.4
unless this table adds a member.

| Command (4.2) | Path | Request body | Result |
| --- | --- | --- | --- |
| `team create` | `/v1/team/create` | `{"team_name", "human_label"?}` | 4.4.10, plus `credential` (§3) |
| `team join` | `/v1/team/join` | `{"join_secret", "human_label"?}` | 4.4.10, plus `credential` (§3) |
| `team leave` | `/v1/team/leave` | `{"team_ref": <team>}` | 4.4.10 |
| `team members` | `/v1/team/members` | `{"team_ref": <team>}` | 4.4.10 |
| `team rotate-secret` | `/v1/team/rotate-secret` | `{"team_ref": <team>}` | `{"team_ref", "team_name", "secret_version", "rotated_at", "join_secret"}` (§3a) |
| `team revoke-member` | `/v1/team/revoke-member` | `{"team_ref": <team>, "principal_ref", "ban"?}` or `{"team_ref": <team>, "joined_secret_version_lte"}` | 4.4.10 |
| `team transfer` | `/v1/team/transfer` | `{"team_ref": <team>, "principal_ref"}` | 4.4.10 |
| `team take-in` | `/v1/team/take-in` | `{"join_secret", "team_name", "human_label"?, "retry_key"?}` | 4.4.10, plus `credential` (§3, §3b) |
| `team open-move` | `/v1/team/open-move` | `{"team_ref": <team>, "ticket_days"?}` | `{"team_ref", "team_name", "ticket", "ends_at", "replaced"}` (§3b) |
| `team close-move` | `/v1/team/close-move` | `{"team_ref": <team>}` | 4.4.10 |
| `team move` | `/v1/team/move` | `{"team_ref": <team>, "adapter", "url", "certificate"?, "ticket"}` or `{"team_ref": <team>, "clear": true}` | 4.4.10 (§3c) |
| `team moved` | `/v1/team/moved` | `{"team_ref": <team>, "with_ticket"?: boolean}` | 4.4.10, plus `ticket` when it was asked for (§3c) |
| `session register` | `/v1/session/register` | `SessionRegistration` (4.4.2), plus `team_ref: <team>` | 4.4.2's result, plus `server_capabilities`? (§3d), and `person_id`? or `waiting_id`? (§3e) |
| `session heartbeat` | `/v1/session/heartbeat` | `{"session_id": <session>, "heartbeat": HeartbeatRequest}` (4.4.4) | 4.4.4's result |
| `session list` | `/v1/session/list` | `{"team_ref": <team>, "session_id"?: <session>, "include_offline"?: boolean}` | 4.4.3's list result |
| `session close` | `/v1/session/close` | `{"session_id": <session>}` | `{"session_id", "state": "offline"}` |
| `message send` | `/v1/message/send` | `SendRequest` (4.4.6) | `SendResponse` (4.4.7) |
| `message receive` | `/v1/message/receive` | `{"session_id": <session>, "limit"?, "after"?, "wait_seconds"?, "board_after"?}` | `{"messages": MessageEnvelope[], "cursor", "board_moved"?}` (§4, §3d) |
| `message ack` | `/v1/message/ack` | `{"session_id": <session>, "message_ids": […]}` | `{"acked", "unknown"}` (4.4.8) |
| `board push` | `/v1/board/push` | `{"team_ref": <team>, "changes": [{"path", "content"}]}` | `{"accepted", "known", "differs", "refused"}` (§3d) |
| `board changes` | `/v1/board/changes` | `{"team_ref": <team>, "after"?, "limit"?, "wait_seconds"?}` | `{"changes", "cursor", "more", "reset"}` (§3d) |
| `board people` | `/v1/board/people` | `{"team_ref": <team>}` | 4.4.12 (§3e) |
| `board confirm` | `/v1/board/confirm` | `{"team_ref": <team>, "lines"?, "all"?, "move_done"?}` | 4.4.12 (§3e) |
| `board join` | `/v1/board/join` | `{"team_ref": <team>, "into", "person_id"}` | 4.4.12 (§3e) |
| `board part` | `/v1/board/part` | `{"team_ref": <team>, "principal_ref"}` or `{"team_ref": <team>, "person_id"}` | 4.4.12 (§3e) |
| `board owner` | `/v1/board/owner` | `{"team_ref": <team>, "person_id", "owner"}` or `{"team_ref": <team>, "principal_ref", "owner": false}` | 4.4.12 (§3e) |
| `board name` | `/v1/board/name` | `{"team_ref": <team>, "person_id"?, "name"?}` | 4.4.12 (§3e) |
| `board describe` | `/v1/board/describe` | `{"team_ref": <team>, "person_id"?, "says"}` | 4.4.12 (§3e) |
| `board open` | `/v1/board/open` | `{"team_ref": <team>}` | 4.4.13 (§3f) |
| `board invite` | `/v1/board/invite` | `{"team_ref": <team>, "name"}` or `{"team_ref": <team>, "person_id"}` | 4.4.13 (§3f) |
| `board withdraw` | `/v1/board/withdraw` | `{"team_ref": <team>, "invitation_id"}` | 4.4.13 (§3f) |
| `board remove` | `/v1/board/remove` | `{"team_ref": <team>, "person_id"}` | 4.4.13 (§3f) |
| `file push` | `/v1/file/push` | `{"team_ref": <team>, "upload", "file_id"?, "size", "print", "at", "bytes"}`, one request for each piece | `{"here", "file"?}` (§3g) |
| `file read` | `/v1/file/read` | `{"team_ref": <team>, "file_id", "at"}`, one request for each piece | `{"file", "at", "bytes"}` (§3g) |
| `file missing` | `/v1/file/missing` | `{"team_ref": <team>, "after"?, "cannot_come"?}` | `{"file_ids": […], "more", "exempt"?}` (§3g) |
| `profile revoke-credentials` | `/v1/credential/revoke` | `{}` | `{"revoked": true}` |
| (none) | `/v1/info` | `{}` | `{"contract_version": "1", "server": {"name", "version"}, "capabilities"?: […]}` |

`describe`, `profile init`, `profile status` and `profile reset` are answered by the adapter from its own files;
`profile reset` first asks `/v1/credential/revoke`, best effort. `message watch` is the adapter's loop over
`/v1/message/receive`, `/v1/message/ack`, `/v1/session/heartbeat` and `/v1/session/close` (§4).

`/v1/info` needs no credential and says nothing about any team.

## 3. Principals and credentials

A principal is the server's record of one member's installation. A credential names exactly one principal.

- **`team create` and `team join` with no credential, or with one the server does not know**, create a principal.
  The result carries `credential`, a new credential for it. The adapter writes it to its credential file (mode
  0600) and never prints it.
- **`team create` and `team join` with a known credential** act for that principal. When a join's principal was
  a member of that team before and left, the same membership is re-activated: the same `principal_ref`, and
  `rejoined: true` (4.2). The result carries no `credential`, or a new one that replaces the old.
- **A rejected join** is `unauthorized` with text that is byte-identical for a wrong secret, an unknown team and
  a banned principal (4.5.7), and creates nothing.
- **`/v1/credential/revoke`** makes the presented credential unknown to the server. The principal's membership
  is not changed by it.
- **Every other endpoint** needs a known credential, else `unauthenticated`. A known credential whose principal
  is not an active member of the team a request names (`team_ref`, §2), or of the team of the session it names,
  is `unauthorized` on every endpoint that touches a team, its sessions or their messages, with the
  byte-identical text of 4.5.7 for a team that exists and one that does not. `/v1/team/leave` is the one
  exception: leaving a team the principal is not an active member of answers `left: true` and changes nothing
  (4.4.10: idempotent).
- **Who may create a team.** A server may require a creation token on `/v1/team/create`, sent as the header
  `Brigade-Create-Token`; a missing or wrong token is `unauthorized`. The token is the operator's, is read by the
  adapter from a file and never from argv, and is not part of version 1's required surface. A server that takes
  teams in by request holds `/v1/team/take-in` to the same token (§3b).

The join secret has BAP/1's format, `brg1.<team_ref>.<secret>` (4.4.10), and the server keeps what it needs to
check one, never the secret itself where a hash will do.

## 3a. The owner and the administration endpoints

Added on 2026-11-12 (work item 274). A server may leave these three endpoints out (§5).

- **The owner** of a team, or each of them where a server has several (§3e), is the principal that created it, or that took it in by request (§3b), until
  `/v1/team/transfer` names another. A server may hold a team that has no owner yet, one its operator took in
  from another backend: how that team gets its owner is the server's own rule, and until it has one every
  administration request is refused.
- **Who is answered.** A request with no known credential is `unauthenticated`. A principal that is not the team's
  owner, or is its owner and not an active member, is `unauthorized` with the byte-identical text of 4.5.7, the
  same for a team that does not exist.
- **`/v1/team/rotate-secret`** gives the team a new join secret, `brg1.<team_ref>.<secret>` with the same
  `team_ref` and a new secret part of at least 128 random bits. The previous secret no longer joins. No
  membership changes. `secret_version` is the team's count of secrets from 1, and `rotated_at` is the server's
  time. The result's `join_secret` is the one place the server shows the new secret: the adapter writes it to the
  file `--secret-file` names (mode 0600) and answers BAP/1's result, which carries `secret_file` and no secret.
- **`/v1/team/revoke-member`** has BAP/1's two forms and its two results (4.4.10). A revoked member's sessions in
  the team are closed, and a receive of its that waits is answered `unauthorized` within one second (§4). A
  banned principal's join is the rejected join of §3. `joined_secret_version_lte` is an integer from 0 to
  2147483647; a request with both forms, or with `ban` beside `joined_secret_version_lte`, is `invalid_input`.
- **`/v1/team/transfer`** makes an active member the owner (4.4.10).
- **`/v1/team/join`** records the version of the secret the member joined with, and `/v1/team/members` carries
  it as each member's `joined_secret_version`.
- **`/v1/info`** of a server that carries these endpoints lists `"team.admin"` in `capabilities`, an array of
  BAP/1 capability names that is absent or empty otherwise.

## 3b. Taking a team in, and moving its members

Added on 2026-11-14 (work item 328, [ADR 0006](decisions/0006-take-a-team-in-and-open-its-move-by-request.md)). A
server may leave these three endpoints out (§5).

- **`/v1/team/take-in`** takes in a team that exists on another backend, for a caller that presents the join
  secret the team has there. The team keeps that secret and the `team_ref` inside it. The request needs no
  credential, as `/v1/team/create` and `/v1/team/join` need none: it acts for the principal a known credential
  names and otherwise creates one, whose `credential` rides the result (§3).
  - **Who may.** Whoever may create a team. A server that requires a creation token on `/v1/team/create` requires
    it here, in the same header, and refuses a request without it with the bytes it refuses a creation with,
    before it reads anything of the body beyond that it is one JSON object.
  - **A team the server does not hold** is taken in under the `team_ref` inside the secret, with the request's
    `team_name`, and in the same step the caller becomes an active member of it and its owner (§3a). `taken_in`
    and `owner` are `true`. The server keeps what it needs to check the secret, as for a team it created, and
    never the secret.
  - **A team the server holds** makes the request a join, by every rule of `/v1/team/join`: what joins is the
    team's current secret or the ticket of its open move, a banned principal is refused, and a team that has no
    owner yet gets one by the server's own rule (§3a). `taken_in` is `false`, `owner` says whether the caller
    owns the team once the request is answered, and `team_name` is the team's own: the request's is not read. So
    a request is safe to repeat. One that is repeated without the credential its first answer carried acts for a
    new principal, which joins as a member, unless it is the take-in made again with its retry key (below).
  - **A team the server holds under another secret** is `conflict` with `details.reason = "other_join_secret"`,
    and so, byte for byte, is the request of a principal the team banned. Nothing is made.
  - **`retry_key`** is optional: an opaque string of 22 to 128 characters from a credential's alphabet (§1),
    which the client minted from at least 128 random bits for this take-in and shows to nobody but the server. A
    take-in needs no credential, and the credential of the owner it makes is in its answer alone: when that
    answer never arrives, nobody holds it. The key is what lets the machine that made the request make it again.
    A request without the member is answered as one always was. A value that is not of that form is
    `invalid_input` naming `retry_key`, in words that hold nothing of it, checked after the rest of the
    request's shape and before anything the server holds is looked at, so the refusal is the same whatever team
    is there. A server keeps a hash of the key, never the key, with the record of the take-in, when the request
    made a principal and made it the team's owner: by taking the team in, or, on a team that had no owner, by
    the join. Any other request keeps none, so no later take-in can put another key in the place of the owner's.
    A team keeps a key for its owner alone, and for no longer than that owner is without a credential of its own
    (below).
  - **A take-in made again.** A request for a team the server holds that carries the team's current join secret,
    the `retry_key` whose hash the server keeps, and no credential the server knows, is not the join of a new
    principal. It is answered for the principal the first request made, by the rules of a join for that
    principal, and the result carries a new `credential` for it; every credential that named the principal
    before is unknown from then on, so the one the lost answer carried admits nobody. `taken_in` is `false` and
    `owner` is `true`. Nothing else changes, and the server keeps the key: the answer of a take-in made again
    can be lost as the first was, and the request is made again as often as that happens. Another key, and no
    key, with the right secret is the plain join above, and no answer says whether a team keeps a key; the key
    with another secret is the `conflict` above; the key with the ticket of the team's move is the join the
    ticket is; and a request with a known credential acts for that credential's principal whatever key it
    carries. **The key ends** no later than the first request, made with that principal's own credential, that
    changes what the server holds, and no earlier than the first request made with that credential at all. From
    then on the principal holds a credential, the key has nothing left to stand in for, and the same take-in is
    the plain join above, in the bytes it has on a team that never kept a key: a request that arrives a second
    time takes nothing from a principal that has acted. `brigade-server` ends the key with the first record such
    a request leaves: a session registered, the credential made unknown (§3), the team's move opened or closed,
    where the team went recorded or that record cleared (§3c),
    a member revoked, the team transferred or left, a team joined or created; what that principal reads, and
    what it is refused, leaves none. A request of anybody else's ends the key on no server. A team that gets
    another owner keeps no key, and `/v1/team/rotate-secret` ends the key as it ends everything that let anyone
    in before it. The bundled adapter mints the key before the request, keeps it in a file of mode 0600 beside
    its credential, and removes that file once a take-in is answered: after the credential its answer carried is
    written, or at once when the answer carried none because the request acted for the credential the profile
    holds. So the file outlives a take-in whose answer was lost and one that was refused, for the next run of
    the command. It outlives one answer more: a take-in that carried a key an earlier run kept and was answered
    `owner: false` for the credential the profile holds. The server did not look at that key, and it may be the
    key of the owner the earlier run made; the adapter says on stderr what makes that take-in again: `profile
    revoke-credentials`, and the same take-in. A server honours a key it keeps whether or not that file is still
    there.
  - A `join_secret` that is malformed is `invalid_input` as on a join, and a `team_name` that breaks
    `/v1/team/create`'s rule is `invalid_input` naming `team_name`, checked before the secret's format.
  - The `team_ref` inside the secret is the caller's choice, and a server keeps it. So a server may hold it to
    a cap of its own and refuse a longer one as `invalid_input` naming `join_secret`, whether or not it holds
    the team: a server need not keep a megabyte it was sent (§5). `brigade-server` takes 256 code points.
- **`/v1/team/open-move`** opens the move of the team's members from the backend the team leaves. The team gets
  a **move ticket**: a second join secret, `brg1.<team_ref>.<secret>` with the team's `team_ref` and a secret
  part of at least 128 random bits, that `/v1/team/join` admits until `ends_at`. `ticket_days` is an integer from
  1 to 365, and 30 when it is absent. A join the ticket admits never makes the team's owner. A team has one
  move: opening another puts a new ticket in the place of the one before, which admits nobody from then on, and
  `replaced` says that it did. `ends_at` is the server's time, on a whole second. The result's `ticket` is the
  one place the server shows the ticket: the adapter writes it to the file `--ticket-file` names (mode 0600) and
  answers BAP/1's result, which carries `ticket_file` and no ticket.
- **`/v1/team/close-move`** closes the move: its ticket admits nobody from then on, and every member it admitted
  stays a member. For a team that has no move `closed` is `false` and nothing changes.
  `/v1/team/rotate-secret` closes a team's move as well.
- **Who is answered** the two requests of a move: the team's owner, by §3a's rule and with its refusals.
- **`/v1/info`** of a server that carries these endpoints lists `"team.take_in"` in `capabilities`.

## 3c. The record of where a team went

Added on 2026-11-15 (work item 341, [ADR 0010](decisions/0010-keep-the-record-of-a-teams-move-on-the-server-it-leaves.md)). A
server may leave these two endpoints out (§5). Section 3b is the server a team moves **to**; this section is the
server a team **leaves**. They are BAP/1's `team move` and `team moved` (4.4.10), which let a member's session
follow its team on the word of the backend the member joined it on.

- **`/v1/team/move`** records, on this server, where the team went, or clears that record.
  - **A record** is `adapter`, `url` and an optional `certificate`, as the team's file names them at the backend
    the team went to, each within BAP/1's cap (64, 2048 and 128 code points), and `ticket`: the move ticket that
    backend made for the team, a join secret `brg1.<team_ref>.<secret>` that carries this team's `team_ref`. A
    second record takes the place of the first. The result is 4.4.10's: `team_ref`, `moved: true`, `adapter`,
    `url`, `recorded_at`, which is the server's time, and `certificate` when the record has one. It never
    carries the ticket.
  - **A clear** is `clear: true` beside `team_ref` alone. The result is `{"team_ref", "moved": false}`, for a
    team that had a record and for one that had none, so the request is safe to repeat.
  - **What is refused.** A missing or empty `adapter` or `url`, and any of the three over its cap, is
    `invalid_input` naming the member. A `ticket` that is missing, that is not a join secret, that carries
    another `team_ref` than the request's, or that is longer than the server keeps is `invalid_input` naming
    `ticket`, in words that hold nothing of it: a ticket of another team would admit nobody where the team
    went. `clear: true` beside an `adapter`, a `url`, a `certificate` or a `ticket` that is not `null`, an empty
    one included, and a `clear` that is neither a boolean nor `null`, is `invalid_input` naming `clear`.
    `clear: false`, like a `clear` that is `null`, is the same as no `clear`: the request is then a record. A
    server keeps the ticket, so it may hold it to a cap of its own, of 512 code points or more:
    `brigade-server` takes 1024.
- **`/v1/team/moved`** answers the record: 4.4.10's result, `{"team_ref", "moved": false}` for a team with none.
  `with_ticket: true` asks for the ticket as well, and the result of a team with a record then carries it as
  `ticket`; absent or `false`, no answer carries it. The adapter asks for it only when it was given a
  `--ticket-file`, writes it to that file (mode 0600) and answers BAP/1's result, which carries `ticket_file`
  and no ticket.
- **Who is answered.** `/v1/team/move` answers the team's owner only, by §3a's rule and with its refusals,
  checked before any member of the request but its `team_ref` is acted on: every other caller reads the one
  `unauthorized`, for a record, for a clear and for a request that reads as neither. What is answered before
  that check is the same for every caller and says nothing about any team: a body over the cap and a body
  that is not one JSON object are `invalid_input` (§1), a caller with no credential the server knows is
  `unauthenticated` (§3), and a `team_ref` that is missing, empty or not a string is `invalid_input`.
  `/v1/team/moved` answers every active member of the team, by §3's rule: anyone else, a member that left or
  was revoked included, is the byte-identical `unauthorized` of 4.5.7.
- **The record changes nothing else.** The team stays on the server as it is: no membership ends, no session is
  closed, and no join, registration or message is refused for it. A member that has not followed yet still
  reaches the team here, and that is how it reads the record. Ending the team here is no part of a move.
  `/v1/team/rotate-secret` and `/v1/team/transfer` leave the record as it is: a rotation ends what let anyone
  in here, and the record lets nobody in here. A server whose operator can take a team away from its owner
  clears the record when it does, because the record is the owner's word.
- **The ticket is kept as it was given.** A server keeps the hash of every other secret (§1, §3, §3b). It
  cannot keep the hash of this one: an active member is handed it, to present it where the team went. So a
  server keeps the ticket itself, for as long as the record stands, wherever it keeps the team, and whoever
  can read that can read the ticket. It is in no line the server writes and in no answer but the one that
  was asked for it.
- **`/v1/info`** of a server that carries these endpoints lists `"team.move"` in `capabilities`.

## 3d. A team's board

Added on 2026-12-23 (work item 583, [ADR 0056](decisions/0056-exchange-the-board-as-a-union-of-change-files-by-position.md)).
A server may leave this section out (§5). The `rest` adapter asks for it since work item 584 (BAP/1 4.4.11).

A team's board is a set of **change files**, each a path and a content that never change. A server keeps every file it
is given and hands each on to whoever lacks it. What the files add up to is for their readers: a server need not read
one, and it never refuses or changes a file because of what it says. A server with §3e reads the labels in them, and
adds files of its own under `people/`, and under `items/` and `lists/` where a team's owner has it bring a board of another tool ([ADR 0126](decisions/0126-write-a-boards-work-items-for-a-connection-that-the-teams-owner-made.md)).

- **A path** is one or two directories and a file's name, with `/` between them. A directory is 1 to 32 characters of
  `a-z`, `0-9` and `-`, and none of the names Windows keeps for devices: `con`, `prn`, `aux`, `nul`, and `com` or `lpt`
  with one digit. The file's name is nine digits, `-`, thirteen digits, `-`, eight characters of `0-9a-f`, and `.json`.
- **A content** is one whole JSON document, of any shape and at most 1 MiB. Whoever reads it says what a member given
  twice or half a surrogate pair means; to the server both are JSON. A server reads at least 10,000 levels of nesting.

**`/v1/board/push`** gives the server files. `changes` has 1 to 500 of them. Two or more have at most 1 MiB of content
together; one may have 1 MiB alone. JSON can write that as six times as much, so this path takes a body of 8 MiB. The
answer names each path in one of four lists, but for the last case below. A path given twice in one push is answered
as two pushes would answer it.

- `accepted`: the paths that are new. The server has them on its disk before it answers.
- `known`: the paths it has with the same content. A push made twice does no harm.
- `differs`: the changes it has under a path with **another** content, each `{"path", "content"}` with the server's
  own. The first content a path had here stays, and the caller takes it for its own.
- `refused`: each `{"path", "reason"}`, with `path` for a path of another form, `not_json`, `too_long` or `not_yours`. The last is for a
  change that marks a file as gone for good (`"for_good": true`) while the server has that file's bytes: only the server says that of a file it has.
  Of a file that it does not have, the change is taken, because the server that the team moved from said it. While the
  team's move is open, and for a file on the list of §3g afterwards too, a change by anybody but an owner is in none of the lists, and so is one
  that the server cannot tell of at the moment or that no longer fits in the hour (below). Such a change is not counted, and the rest of the push is answered as ever. A reader takes a reason that it
  does not know as refused all the same; a later server may have more of them.
- `differs` holds as much as fits in 1 MiB and always at least one when any differs. A path that did not fit is in none of
  the lists: the caller pushes it again.

One principal may push so many bytes of new files in an hour, a number of the server's own: over it the whole push is
`rate_limited` with `reason` `board_bytes`, and nothing of it is kept. `brigade-server` takes 64 MiB.

**`/v1/board/changes`** answers what is new, in the order the server got it: `changes`, as many as fit in 1 MiB, at least
one when there is one, and at most `limit` (1 to 500, default 500).

- **`cursor`** is an opaque string of at most 256 characters that stands for everything up to the last change of this
  answer. It goes into the next request as `after`; without `after` the answer begins at the beginning. `more` says that
  there is more already.
- **`reset`** is `true` when the server does not know `after`, as one put back from an older copy of its disk does not,
  and the answer then begins at the beginning. The caller forgets what it believed this server has, so that it pushes
  what the server lost.
- **`wait_seconds`** is §4's: 0 to 30, and the server holds a request whose answer would be empty until there is a change.
- **What the caller believes the server has** is what these answers gave it, up to the cursor it holds, and nothing
  else: neither `accepted` nor `known`. A server put back from an older copy still knows a cursor from before that copy
  and says no `reset`, but it has lost what was pushed after. A caller that goes by the answers pushes it again.
- **A content here is the server's, and replaces the caller's** under the same path, as one in `differs` does.
- A push answers no cursor: one taken from it would pass over what others pushed in between.

**`board_after`** in a `/v1/message/receive` is a cursor of the board. The answer then has `board_moved`: whether the
session's team has a change after it, or a board that the cursor is none of. A receive that waits ends when the board
moves, so a watch hears of both on one request. The changes themselves come from `/v1/board/changes`.

**Who is answered.** Both paths answer every active member of the team, by §3's rule. A wait ends with the refusal when
the caller's membership or credential ends, as in §4.

**`"board.exchange"`** is in the `capabilities` of `/v1/info` of a server with this section, and in
`server_capabilities` of the answer to a registration, a member that has the same list. A session needs no request
more to know whether to exchange its board.

## 3e. The people of a team's board

Added on 2026-12-24 (work item 585, [ADR 0059](decisions/0059-give-a-person-an-id-and-let-the-server-hold-who-is-who.md)).
A server may leave this section out (§5); one that has it has §3d too.

A **person** has an id of 16 characters of `0-9a-f` that never changes, a name, and the labels they go by or went by. An
**installation** is what the rest of this contract calls a principal. A **tie** is the server's record that an
installation is a person. A tie is **confirmed** when the team's owner, or a sign-in, said so, and otherwise only
**shown**, because a label said so.

**What the server writes into the board.** Each person is a change file, `people/<id>/<file>`, pushed by nobody, which
`/v1/board/changes` hands on like any other: `{"v": 1, "item", "seq", "at", "person": {"name", "labels", "into"?}}`, with the person's id as
`item`. Each of `labels` is `{"label", "from"?, "shared_from"?}`: a change of the board that carries the label and no id is that
person's from `from`, or always, and nobody's in particular from `shared_from`. `into` is the person this one turned out
to be. A file is only for display. Members can push such files as well (§3d refuses none for what it says), so a server
never reads a tie from one, and where a pushed file says something else of a person than the server does, the server writes
its own after it.

**When the persons are made.** With the team's first push, or at the first start of a server that already keeps the
team's board. Before that the team has none, and nothing here costs it anything. There is one person for each different
label, letter case aside: the labels of the members, those who left included, and those the board's changes carry. Such
a person's id is the first 16 characters of the SHA-256, in hexadecimal, of `brigade person`, a line feed, the
`team_ref`, a line feed and the label in lower case, so another server makes the same. Every other id is random.

**Who is tied, by a label.**

- When the persons are made: every active installation, to the person of its label, unless a member who left had that
  label too.
- Later: a new installation whose label nobody has or ever had, to the new person made for it. One without a label is
  always a person of its own.
- Any other installation is tied to nobody and **waits** for the owner. From the time it joined, a change that carries
  the label alone is nobody's in particular.
- A tied installation that joins again under another label stays the same person, who has the new label too, and is shown by it unless somebody else goes by it or went by it. Whoever was shown by it before, and did not wait then, is shown by it again.
- An installation that leaves takes nothing with it: its person keeps what it did, and a label ties nobody else to it.
- **While a team is moving in**, a label ties nobody but the owner's own installation, which is confirmed, and that one too
  only while nobody else is the label's person and no file gave that person another label or name. A team is
  moving in from its take-in (§3b) until its owner says `move_done`, and so is a team that a server kept before it had
  this section. The persons that the arriving board's files name are taken over as names, 500 at the most, and nothing for
  a person that an installation is tied to. Whom such a file says a person turned out to be is a line for the owner, and until the owner confirms it the
  server's own file leaves it out. A harness pushes `people/` before the rest of a board, so that they are there first.

**`/v1/board/people`**, **`/v1/board/confirm`**, **`/v1/board/join`** and **`/v1/board/part`** are BAP/1's 4.4.12, for
the owner alone; anyone else gets §3a's `unauthorized`. What waits is:

- each active installation that has a label and is tied to nobody, once for every person its label names;
- each label whose changes on the board begin before the installation that has it joined: they show the label until the
  owner says whose they are;
- each person that the files of a team that moved in say is another: `into` is that one, and the line is always `apart`.

Any other line stands `apart` when two active installations have its label, when the label names two persons, or when its
person goes by another label as well. An installation whose person may be another, by the last kind of line, is `apart`
too. `lines` that name one installation twice, or give one label's past to two persons, are `invalid_input`. An answer
has at most 2,000 lines, those that are not `apart` first, and `"more": true` when there are others. `all` confirms the ones
it leaves out too. A team has at most 1,000
persons; a `part` over that is `conflict` with `reason` `people`.

**`/v1/board/name`** is BAP/1's 4.4.12 too, for every member of the team. Added on 2026-12-27 (work item 674,
[ADR 0091](decisions/0091-show-a-person-by-a-name-of-their-own.md)): a server from before it answers `not_found`, as to
every path it does not know. The name is cleaned and cut as a label is, and one with nothing left of it is
`invalid_input` with `details.reason = "nothing_to_read"`. A person's file then has the given name as its `name`, and beside it
`"named": {"label", "by_id", "at"}`: the label they go by now, who gave the name and when. A reader that does not know `named`
shows the name. A server that takes in a team with its board takes the names in too.

**`/v1/board/describe`** is BAP/1's 4.4.12 too, for every member of the team. Added on 2026-12-31 (work item 796,
[ADR 0139](decisions/0139-say-of-a-gateway-that-it-is-one-and-of-a-person-what-they-do.md)): a server from before it answers `not_found`. `says` is
one line of at most 80 characters: over that it is `invalid_input` with `reason` `too_long`, with nothing left to read `nothing_to_read`, and with a credential's form
`secret_shaped`. The person's file has it as `says`. A server from before this writes no `says`, and a reader that does not know it passes over it.

**A gateway that the server runs itself** is no person, and has an entry of its own among them: one for each kind in a team, with an id that the server computes from
the team and the kind. The server makes it when it first runs the gateway for the team, ties the gateway's installation to it with a tie that is not `confirmed`, and does so again
whatever that installation was tied to in between. The entry begins empty: whoever the installation was until then keeps their id and all that they did, until an owner joins them into it. It keeps which installations are its own, and only it adds one: any other that is in the team and tied to the entry, one that comes back among them, becomes a person of its own, with a tie that is not `confirmed`. Its file and `/v1/board/people` have `"gateway": {"kind", "name", "says", "ended"?}` for it, and for nobody else. Its `name` in both is what it was given, or else the one in
`gateway`. For it `/v1/board/join`, `/v1/board/part`, `/v1/board/owner`, `/v1/board/invite`, and `/v1/team/transfer` to its installation, answer `conflict` with `reason` `is_a_gateway`, since the same day. One
`/v1/board/join` is let through, with the entry as `into`: of somebody whose one label is that of the gateway's installation, with no active installation, no account, no open invitation, no owner's place, no name that an owner gave them, and not removed from the app. An owner reads in `gateway` of `/v1/board/people` who that is, `"before": [{"person_id", "name"}]`, absent where there is nobody.
Where an owner had joined a gateway with a person on a server from before this, the server sets the two apart, and an owner reads for 30 days in `gateway` of `/v1/board/people` `"apart": {"people": [{"person_id", "name", "named"?}], "at"}`. `named` is `true` of whoever would be in `before` but for the name that an owner gave them. Whoever is the entry by now is left out, and `apart` with the last.
A server from before this lists the entry as a person and keeps its id, and a reader that does not know `gateway` shows a person.

**`person_id`** in the answer to a registration is the person the caller's installation is tied to, absent while it is
tied to nobody and while the team has no persons.

**`waiting_id`** in that answer is there while the installation waits for the owner, and never beside `person_id`. Added on
2026-12-27 (work item 692, [ADR 0096](decisions/0096-give-whoever-waits-an-id-of-their-own-and-mark-their-name.md)); a
server may leave it out. It has a person's form, is random, is the installation's alone and stays the same until the owner has
spoken. A harness writes it as `waiting_id` in each change of the board. The server gives it to nobody but that installation, and
no answer of §3e names it before then: `/v1/board/confirm`, `join` and `name` take it for nobody, and a file of a person under it
is not taken for one. As with every id in a change, the server does not compare it with who pushes.

- A `part` of the installation makes the new person under that id.
- **A sign-in from it (§3f) by an account that nobody has makes that person too, and they go on waiting.** The person's file then has `"waits": true`, which a
  reader takes as it takes nobody: the name is not confirmed. A line `into` waits for each person who goes by the label, unless one alone is left who is not waiting. It ends with the owner's word: that line, a `join`, or
  a `part` of one of their installations, which leaves them who they are, with all of them; a second `part` parts that one. A word about somebody else, such as that a third person is this one, does not end it, and a `join` into them does when the other one is known by that name, with an installation, or when it leaves nobody that they could be. A server that such a team moves to takes `waits` over from the file,
  and no later file takes it back.
- The same holds of the first installation that is tied to a person who was invited in the name of somebody else who is there, unless the owner has said of that person that they are nobody else.
- **Whoever is invited in a name that means somebody of the team waits from the moment they open the link** (§3f). Added on 2026-12-28 (work item 707,
  [ADR 0097](decisions/0097-have-whoever-is-invited-under-a-colleagues-name-wait.md)). They have no `waiting_id`, because they have no installation: they are a person with `"waits": true` and a line `into` each person whom the name can mean.
  The question stays when the name is no longer that person's, and a server that the team moves to reads from all the files of a person which names they had, unless it knows them by itself already.
  When they then sign in from the machine of that very person, one line asks whether the two are one, and they wait no more.
- **`/v1/board/part` with `person_id`** in place of `principal_ref` says of a person that they are nobody else, and ends their waiting. Both, or a person who turned out to be another, are `invalid_input` naming `person_id`; neither is `invalid_input` naming `principal_ref`.
  It changes nothing of somebody who does not wait. Added on 2026-12-28 as well: a server from before it answers `invalid_input` naming `principal_ref`.
- Any other word on it, a confirmation or a sign-in from it by an account that is somebody's, ties the installation to a person who has another id. The server then
  writes a person's file under the waiting id with `into` that person. It says that somebody who waited is this person, and not which
  installation it was. In a team that has 1,000 persons there is no such file, and what was written while waiting stays nobody's.
- A server that such a team moves to reads that file as any other: `into` is a line for its owner.
- **A label that is what stands before the at sign of a person's label**, without case, waits for the owner as one of theirs does, because an app shows an address so: `bob` beside
  `bob@example.com`. A confirmation of the whole list leaves such a line out. It makes no person of its own out of a push in a team that has moved in. As a given name it is `name_taken`, unless
  the team's owner gives it to a person who has such an address too. An address beside a label that somebody goes by and that was there first, and two addresses with one short form, wait for nobody.
- **A label that can mean somebody of the team in another way waits for the owner as well**: a name that a person was given, or had before, and the name that somebody was invited by. Added on 2026-12-28 (work item 712,
  [ADR 0099](decisions/0099-have-a-machine-wait-under-any-name-that-can-mean-somebody.md)). So does an address when what stands before its at sign is such a name, or a label that somebody went by before, and nobody goes by that as their label now. There is a line for each person it can mean, always `apart`, and for those who wait themselves only where there is nobody else. Such an installation, and one that waits with a given name, goes on waiting when the name is no longer
  that person's: a word of the owner about the installation ends it, a label of its own that nobody has or had, or its own link opened by somebody whom the team knows already and who does not wait themselves. The owner's own installation waits for no name that somebody only had or was invited by.
- **The file of whoever turned out to be a person who waits has `"waits": true` as well**, for as long as that person waits: another server reads the two apart until its own owner has spoken.
- A pushed file under a waiting id says nothing: the server writes one after it, with the installation's label and `"waits": true`, unless its number is the highest there is.

**`/v1/board/owner`** is BAP/1's 4.4.12 as well, for an owner alone. Added on 2026-12-30 (work item 773,
[ADR 0129](decisions/0129-let-a-team-have-several-owners-all-equal.md)); a server may leave it out, and one from before it answers `not_found`.
On a server with it, **an owner** is a person, and §3a's rule reads: an installation is answered as the owner when it is the one that made
the team, took it in or was handed it, or when its tie to a person who owns the team is confirmed. A tie that a label made gives nobody
an owner's place, and a line that would give one is `apart`, unless the owning installation is all that the person has.

- When the owning installation's tie is confirmed, its person is an owner, and when two persons turn out to be one, that one is an owner if either was.
- `/v1/team/revoke-member` refuses another owner's installation as `invalid_input` naming `principal_ref`, and by version leaves out every
  installation of an owner. An owner puts out another installation of their own. An owner's installation that joins again after it was put out, or left, has the owner's
  place once the owner signs in from it, where they can act without it.
- An own link of an installation that a label alone ties to an owner makes a person of its own.
- `/v1/board/part` answers `conflict` with `reason` `last_owner` where no owner who can act would be left. A person whose owning installation somebody else parts stays an owner, and the installation is none any more.
- An installation that was revoked or left, and joins again, waits for an owner's word or for its person's sign-in, unless it is all that the person has.
- `/v1/team/transfer` gives the place of the owner who asks to the installation it names; the other owners stay. While the installation that owns the
  team is nobody yet, another owner's transfer is `conflict` with `reason` `owner_waits`.
- `/v1/board/remove` refuses an owner as `invalid_input` naming `person_id`. An owner is let in to the app on nobody's invitation: what ends the
  one they came by does not end theirs.
- A team that moves to another server arrives with one owner, whoever moves it. No file of the board says who owns a team.

**`"board.people"`** is in the two lists of capabilities of a server with this section, as `board.exchange` is, and
**`"board.owners"`** in those of one with `/v1/board/owner`, and **`"board.describe"`** in those of one with `/v1/board/describe`, which says in
`/v1/board/people` and in the persons' files which of them is a gateway of its own.

## 3f. Who opens a team's board in a browser

Added on 2026-12-24 (work item 586, [ADR 0060](decisions/0060-let-a-person-in-by-a-one-time-link-and-an-account.md)).
A server may leave this section out (§5); one that has it has §3e too.

A server with this section can have an **app**: pages under one address, where a person signs in with an **account** at a
provider. The pages and their own requests are no part of this contract, because an app and its server are one release.
This section is what an installation asks for, and the rules by which an account is let in.

**`/v1/board/open`**, **`/v1/board/invite`**, **`/v1/board/withdraw`** and **`/v1/board/remove`** are BAP/1's 4.4.13. A
**link** is an address of the app with a secret after its `#`, so that no request for the page carries it. The server
keeps the secret's hash. Its name, `invitation_id`, is the first 8 characters of that hash.

- **An installation's own link** lives 5 minutes, and the next one ends it. It confirms the tie of §3e: whoever signs in
  with it is the installation's person. The app names the installation first, by its label and the time it joined, and
  signs in nobody who has not said that it is theirs. **It joins no two persons**: when the account is another person's
  already, the installation is tied to that one, and the person it was stays apart. When no other installation and no
  account is that person's, a line `into` waits for the owner, and `/v1/board/part` of the installation takes it back. For
  an installation that waits for the owner, the account becomes a new person with it, and when one person alone goes by
  its label a line `into` waits for the owner. Others that have such a line themselves are not counted. No `link` is in
  the answer when the tie is confirmed and the person has an account.
- **An invitation** lives 7 days and is for a new person, by the name it gives, or for a person of the team, which only
  the owner makes. No name is refused. One that means somebody of the team has `"waits": true` in the answer to `/v1/board/invite`, which a server may leave out: a label of theirs, what stands before the at sign of one, a name they were given or had, or
  the name they were invited by, without case. Whether whoever opens the link waits is judged then, by who is there then. Opened by an account that is in the team already it lets nobody in, and is not used up.
- **A link is used up** when the sign-in completes, not when it is opened. It opens nothing once its maker is let in no
  more, or was removed.
- **One person, one way in.** A link for a person who has an account by now opens nothing.
- A team has at most 500 invitations that nobody has opened: `conflict` with `reason` `too_many_links`. An installation's
  own link is not counted.
- **`/v1/board/part`** moves with the installation each account that came by its own link and by no other that is still the
  person's, and each that nothing else would let in.

**An account is let in** for as long as the invitation it came by stands, or its person has an active installation whose
tie is confirmed. A tie that a label made lets nobody in. The name and the address that a provider gives are shown and
decide nothing.

**What ends it.** `remove` ends the person's accounts, their browsers, the links they made and every link for them; their installations then
make none until that person signs in with an invitation of the owner's. If a person who was removed is joined to another, the removal holds for the
one they are, unless that is the owner, who is never out. A file of the board says nothing of a person who is let in, was
invited or was removed (§3e). A revocation, a ban, a leave and the operator's taking a team back (§3a) end what stood on the memberships
they end. An invitation carries the `joined_secret_version` of the installation its chain began at, through any number of
invitations, so a revocation by version ends every one that a secret of that version or a lower one let in, except those
whose chain began at the owner's installation. `/v1/team/revoke-member` answers `let_out` with whom it let out.

**`/v1/board/people`** and **`/v1/board/confirm`** then have `accounts` and `removed` of a person, and `invitations`.

**`"board.app"`** is in the two lists of capabilities only where people can sign in. A server that has this section and
whose operator has not set the sign-in up answers its four paths, to a member, `conflict` with `reason` `app_not_set_up`.

## 3g. The files of a team's work items

Added on 2026-12-31 (work item 785, [ADR 0134](decisions/0134-let-a-session-open-and-add-files-through-the-adapter-by-path.md)).
A server may leave this section out (§5); one that has it has §3d too.

A server with this section keeps files for the work items of a team's board, and gives them to whoever is in the team. Which work item has a file is said in the board's
changes, by the file's id. So a server with this section reads the changes of a work item, as one with §3e reads the labels.

**`/v1/file/push`** gives the server one piece of a file.

- **`upload`** is a UUID of the caller's own, a new one for each file. `size` and `print`, `sha256:` with the 64 hexadecimal digits of the bytes' SHA-256, are the
  whole file's, and the same in every request of one upload.
- **`at`** is where in the file the piece begins, and `bytes` is the piece, in base64: 512 KiB at most, and none at all in a request that only asks how
  far the file is.
- **`here`** in the answer is how much of the file the server has, from its beginning. The next piece begins there. A piece that the server has
  already does no harm, and one that begins after `here` is not taken: the answer says where to go on.
- **`file`** is in the answer once the server has the whole: what BAP/1's 4.4.14 has of a file. Any request of that upload made again gets the same answer.
- The caller's first request has none of the bytes, so that what is refused is refused before they are sent.

What does not fit is `invalid_input` with `reason` `too_large`, `conflict` with `team_full` or `disk_full`, and `rate_limited` with `files_an_hour`. `conflict` with
`another_file` answers an `upload` that began with another `size` or `print`, and with `not_as_sent` one whose bytes, once all are here, do not have the `print` that was said. The numbers are the
server's own: `brigade-server` takes 25 MB for a file, 5 GB for a team and 250 MB in an hour from one principal, unless its operator set others.

**`/v1/file/read`** answers the piece of a file that begins at `at`, 512 KiB at most, with what the file is. The caller asks again from where the piece ended, until
it has `size` bytes. A file is there while a work item of the team's board has it: any other is `not_found` with `reason` `no_such_file`, whether the server has its
bytes or not, and it is judged at every piece.

**`/v1/file/missing`** answers with the ids of the files that work items of the team's board have and the server lacks, in their order, those after `after` where
the request has it, 1000 at most; `more` says that there are others. A team that came from another server has them (work item 787,
[ADR 0136](decisions/0136-bring-a-moved-teams-files-by-the-fingerprint-its-board-has.md)).

**A file that the board names already** is given with `/v1/file/push` and `file_id`, the board's id for it. The server then holds every piece to the
board: `print` has to be the fingerprint that the board gives, in every work item that has the file, else `conflict` with `another_file`; and an id that no work item has
is `not_found` with `no_such_file`. `file` in the answer has that `file_id` as its `id`. A file that is there already is answered at once, and is not changed. The bounds are
those of every file, but that a server may take what the team lacked when it moved there without the hour's, from an owner of the team. `brigade-server` does: it writes the list down when an
owner first asks `/v1/file/missing` while the team's move is open there, adds nothing to it later, and takes off it what came, what no work item has any more, and what the owner names in `cannot_come`: up to 1000 ids of files that will never come. It tells an owner, and nobody
else, how many are left in `exempt`. Without the member there is no such list.

**Who is answered.** The three paths answer every active member of the team, by §3's rule. A server that has files for some teams only answers the others, to a member, `conflict` with
`reason` `files_not_on`. `brigade-server` does so while files are in trial, until an owner of the team turns them on in the app.

**`"board.files"`** is in the two lists of capabilities of a server with this section.

## 4. Receiving and watching

`/v1/message/receive` is BAP/1's `message receive` with two additions that make a watch cheap.

- **`limit`**: 1 to 200, default 50, oldest first.
- **`cursor`** in every result: an opaque string of at most 256 characters that stands for "everything accepted
  for this session up to now".
- **`after`**: a cursor from an earlier result for the same session. The result then holds only messages
  accepted for the session after that cursor was issued. Without `after` the result holds every accepted,
  unacknowledged message, as `message receive` does. A cursor the server does not recognise is treated as
  absent.
- **`wait_seconds`**: 0 to 30, default 0. When the result would be empty, the server holds the request until a
  message is accepted for the session or the time has passed, and then answers. A message accepted while a
  request waits is in that request's answer within one second. A request that waits is also answered within one
  second of the moment its caller would be refused: `unauthorized` when the principal's membership ends,
  `unauthenticated` when its credential is revoked (4.5.7: a running watch of a member who left ends with
  `unauthorized`, and the conformance suite gives it five seconds).
- **`board_after`**: a cursor of the team's board (§3d). A server without that section ignores it.

A result of a receive without `after` has one more member when there is something to say, **`ended_unread`**: the
messages that this member sent and that nobody acknowledged in seven days, as the event of that name has them
(4.4.9), at most 100, the last to end. It has the session's own, and those of the member's sessions that are offline
or gone. It is in every such result until a session of the member's names the ids to `/v1/message/ack`, which
answers them as `acked`, or for seven days. A client that does not know the member ignores it, and a server that does
not send it keeps to this contract.

A watch is therefore: one receive without `after` (the catch-up), then receives with `after` and
`wait_seconds`, and a receive without `after` at each periodic drain so that an unacknowledged message is
emitted again (4.4.9). Because a waiting receive answers within a second of an acceptance, the adapter advertises
`message.watch.push`.

Receiving never acknowledges. Ownership is checked on every receive: a session that is unknown, foreign or not
the principal's is `not_found` (4.5.7).

## 5. What a version 1 server implements

- Every endpoint of §2 with the semantics of BAP/1's section 4.5, including durable acceptance before the answer
  to a send (4.5.1), idempotency keys (4.5.4), server-stamped identity (4.5.5), team isolation (4.5.6),
  ownership (4.5.7), leases with the server's own clock (4.5.8), retention (4.5.9), and the rate limits, quotas
  and hop counting of 4.5.12.
- The limits, the lease range and the retention floors of BAP/1's 4.4.1 exactly: the adapter advertises those
  constants in `describe` without asking the server, and the conformance suite checks a value at each cap.
  A member BAP/1 gives no cap (`harness`, `harness_version`) may have one of the server's own, of 256 code
  points or more, refused as `invalid_input` like any other: a server need not store a megabyte it was sent.
- The session members behind these capabilities, stored and reported: `session.description`, `session.resume`,
  `session.workspace_label`, `session.inbound`, `session.model`, `session.context_used_tokens`,
  `session.human_label`, `session.brigade_version` and `session.sync_peer`; and `team.create`, `team.join` and
  `team.roster`.

The administration endpoints of §3a are an addition to version 1 that a server may leave out. A server that
carries them says so in `/v1/info`; one that does not answers them `not_found`, as it answers any unknown path.
The adapter asks `/v1/info` before an administration command and answers `config` with
`details.reason = "server_lacks_team_admin"` when the server does not list `team.admin`. Its `describe` names the
capability either way, because `describe` never asks the server anything.

The endpoints of §3b are a second addition a server may leave out, in the same way: a server that carries them
lists `team.take_in` in `/v1/info`, one that does not answers them `not_found`, and the adapter asks `/v1/info`
before each of the three commands and answers `config` with `details.reason = "server_lacks_team_take_in"` when
the server does not list it.

The endpoints of §3c are a third addition a server may leave out: a server that carries them lists `team.move`
in `/v1/info`, and one that does not answers them `not_found`. The adapter asks `/v1/info` before each of the two
commands. For `team move` it answers `config` with `details.reason = "server_lacks_team_move"` when the server
does not list it. For `team moved` it answers `{"team_ref", "moved": false}` and asks the server nothing more:
BAP/1 has a backend that cannot say whether a team moved answer that it did not (4.4.10), and a member's harness
then does what it does for a team that did not move. Every `brigade-server` before 0.8.0 is such a server.

Section 3d is a fourth addition a server may leave out: a server that carries it lists `board.exchange`, and one that
does not answers its two paths `not_found`, sends no `server_capabilities` that names it, and ignores `board_after`. The
adapter asks nothing beforehand: a harness goes by the registration's `server_capabilities`, and a board command at such
a server is `config` with `details.reason = "server_lacks_board_exchange"`.
Every `brigade-server` before 0.11.0 is such a server.

Section 3e is a fifth addition, left out in the same way: a server that carries it lists `board.people`, and one that
does not answers its four paths `not_found` and sends no `person_id` and no `waiting_id`. The adapter then answers `config` with
`details.reason = "server_lacks_board_people"`. Every `brigade-server` before 0.11.0 is such a server.

Section 3f is a sixth addition, left out in the same way: a server that does not carry it answers its four paths
`not_found`, and the adapter then answers `config` with `details.reason = "server_lacks_board_app"`. At a server that
answers `app_not_set_up` it is `config` with that reason. Every `brigade-server` before 0.11.0 leaves it out.

`/v1/board/owner` of §3e can be left out by itself: such a server answers `not_found` and does not list `board.owners`, and the adapter answers `config`
with `details.reason = "server_lacks_board_owners"`. Every `brigade-server` before 0.76.0 is such a server. So can `/v1/board/describe`, with
`board.describe` and `"server_lacks_board_describe"`, and every `brigade-server` before 0.78.0 is one without it.

Section 3g is a seventh addition, left out in the same way: a server that does not carry it answers its three paths
`not_found`, and the adapter then answers `config` with `details.reason = "server_lacks_board_files"`. Every `brigade-server` before 0.77.0 leaves it out, and
so does a later one that has no app or whose operator turned files off.

## 6. Proving a server

Run Brigade's conformance suite through the bundled adapter against the server:

```
bin/brigade-conformance --env BRIGADE_REST_URL=<base> --adapter bin/brigade -- adapter rest
```

A server is correct when the suite is green, `--slow` included. The suite makes its own teams, so the server
must let the run create them. A server that leaves out the administration endpoints adds
`--skip C-48,C-49,C-50`, one that leaves out the endpoints of §3b adds `--skip C-53,C-54,C-55`, and one that
leaves out the endpoints of §3c adds `--skip C-51,C-52`. One that leaves out §3f, or
has nobody to sign in with, adds `--skip C-59`, one with a single owner for each team adds `--skip C-60`, one without `/v1/board/describe` adds `--skip C-62`, one that leaves out §3e adds `--skip C-58,C-59,C-60,C-62`, as the stand-in
server of `make test` does, one that leaves out §3g adds `--skip C-61`, and one that leaves out §3d adds `--skip C-56,C-57,C-58,C-59,C-60,C-61,C-62`. At a server where a new team has files not on,
C-61 holds that both commands are refused and no more, and says so in a note; `TestFilesOfTheBuiltServer` (`internal/harness/e2e/rest_files_test.go`) then does the rest on `brigade-server`. C-56 and C-57 see §3d as an adapter does; `TestTheBoardsRequests` (`internal/adapters/rest/stub/board_test.go`) asks it all of
the rest, on the stand-in server and, with `BRIGADE_E2E_SERVER` naming a server's binary, on that one.
