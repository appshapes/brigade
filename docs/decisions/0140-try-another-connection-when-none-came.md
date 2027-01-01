# 0140. Try another connection when none came, and never a request that was sent

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

A team's sessions saw `brigade send failed (unavailable): the backend did not answer in time` some times a day, on a server that was up and idle. The same message, sent again at once, was accepted each time, as a new one.

On the machine where it happened, 43,899 `brigade` commands ran in about four hours. 90 of them took 9.5 to 21 seconds, most of them just over 10, which was the limit for a connection. They came at 29 times, of two kinds. Five were silences of ten to fifteen seconds, in which everything that began stalled, to three servers alike, while the machine's Wi-Fi stayed joined. About twenty were one or two connections that stalled for the full ten seconds while others, begun beside them to the same server, were quick. Why single ones stall is not known. The name's lookup was answered in a millisecond, so in both kinds the request had never left the machine.

Each command is a process of its own and makes a new connection. `send` repeated a failed send once, but not after a time-out, because a request that used up its 20 seconds would use up 20 more. A connection that never came was counted as such a time-out.

## Decision

- **The adapter for a Brigade server begins another connection each 5 seconds until there is one.** Those before go on beside it, and the first that is there, its TLS handshake done, is taken. The others are closed. One that fails leaves the others going.
- **All of them together have 17 seconds**, of the 20 that the harness gives a command, and a request ends after 19, so that the command can still say why. A caller with less time keeps its own limit.
- **This lies in the dialler, one level under the request** (`internal/adapters/rest/dial.go`). A request is handed over once, to the connection that was taken, and is never repeated by it.
- **The failure says how far it came.** `no_connection` and `no_handshake` are new values of `details.reason`, optional for an adapter, and `timeout` is left for a request that had a connection. `send` and `decision` repeat none of the three, because the time is used up.
- **What cannot do without the roster has the whole time for it**: `send` with a short id or `--member`, and `decision --to`. They had 5 seconds, which is less than such a silence lasts. With a full id the roster stays an aid of 5 seconds.

## Alternatives considered

- **In `send` alone.** The gaps met commands of every kind, and only the adapter knows how far a request came.
- **To begin the request again, on another connection.** This was built first. A later attempt that failed at once ended an earlier one that was still coming, a kept connection that had gone got no help, and the headers of a request could go out twice.
- **A second try after the first one's ten seconds.** It would fall into the end of the same gap, with too little time left.
- **A second connection and no more.** Its own questions are four seconds apart by the tenth second, so a gap that ends at the thirteenth would be noticed at the sixteenth. As many as there is time for is also the simpler code.
- **One connection with a longer limit.** A connection asks each second for about five seconds, and then after two, four and eight, so the longer it has waited, the later it notices that the network is back.
- **A kept process that holds the connection open.** Much more to build, and a kept connection is silent in the gap too.
- **To repeat a request that was sent, where a key makes that safe.** Only some commands have such a key, and the time is used up.

## Evidence

`internal/adapters/rest/dial_test.go`: a first connection that never comes and a later one that does, and the other way round, also after one that failed; none that comes; a handshake that is not answered, over HTTP/1.1 and HTTP/2; a hundred times several connections that come together, with the request at the server once, one connection kept for the next request and the others closed; a request that was sent and not answered, seen once.

Whether such failures end where they were counted is seen after the release, in the same kind of log: none that fails after ten seconds, and the single kind as commands of about five.

## Consequences

A gap of up to about fifteen seconds is passed over inside one command, which then takes that long and says nothing of it. A single connection that stalls costs five seconds. A command fails after 17 seconds, where it failed after 10, when a server's address gives no answer at all; `send` with a full id takes 5 more, for the roster it then does without.

Behind a proxy it is the connection to the proxy that is begun again, not the one from the proxy to the server, which is the proxy's own.

Where a server is slow to take connections, a client makes up to four instead of one. Each connection that a machine closes keeps its port for a while, 30 seconds on macOS, and a machine has some 16,000 to 28,000 of them. One that has none left cannot connect anywhere: it is refused at once, and a command there says `the backend could not be reached` (`unreachable`), never that it waited. On 2026-12-31 that happened to 268 of 338 commands within two minutes. Four for a request that waits 17 seconds is far from that. A test of this work was not: it opened thousands of connections in minutes and stopped the other work on its machine. Its connections lie in memory now.

The adapter for Supabase is as it was: Brigade is leaving it.

## References

Work item 801; decision `Brigade b3e1850f` on optional additions to the protocol; [BAP/1, 4.6](../protocol-v1.md#46-exit-codes-and-error-codes); [Ride out a network drop](../team-member/use/network-drops.md).
