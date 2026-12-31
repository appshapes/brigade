# 0139. Try another connection when none came, and never a request that was sent

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

A team's sessions saw `brigade send failed (unavailable): the backend did not answer in time` some times a day, on a server that was up and idle. The same message, sent again at once, was accepted each time, as a new one.

On the machine where it happened, 43,899 `brigade` commands ran in about four hours. 90 of them took 9.5 to 21 seconds, most of them just over 10, which was the limit for a connection. They fell into 29 gaps of ten to fifteen seconds, in which the machine's network was silent while its Wi-Fi stayed joined, and they went to three servers alike. The name's lookup was answered in a millisecond. So the request had never left the machine.

Each command is a process of its own and makes a new connection. `send` repeated a failed send once, but not after a time-out, because a request that used up its 20 seconds would use up 20 more. A connection that never came was counted as such a time-out.

## Decision

- **The adapter for a Brigade server begins another connection each 5 seconds until there is one**, for every request. Those before go on beside it, and the first that is there carries the request. The others are closed with the answer.
- **All of them together have 17 seconds**, of the 20 that the harness gives a command. A caller with less time keeps its own limit.
- **A request that was sent is never repeated.** It counts as sent once there is a connection for it. One that is given up before that can no longer have its body read, so its body is never sent.
- **The failure says how far it came.** `no_connection` and `no_handshake` are new values of `details.reason`, optional for an adapter, and `timeout` is left for a request that was sent. `send` and `decision` repeat none of the three, because the time is used up.

## Alternatives considered

- **In `send` alone.** The gaps met commands of every kind, and only the adapter knows whether anything was sent.
- **A second try after the first one's ten seconds.** It would fall into the end of the same gap, with too little time left.
- **A second connection and no more.** Its own questions are four seconds apart by the tenth second, so a gap that ends at the thirteenth would be noticed at the sixteenth. As many as there is time for is also the simpler code.
- **One connection with a longer limit.** A connection asks each second for about five seconds, and then after two, four and eight, so the longer it has waited, the later it notices that the network is back.
- **A kept process that holds the connection open.** Much more to build, and a kept connection is silent in the gap too.
- **To repeat a request that was sent, where a key makes that safe.** Only some commands have such a key, and the time is used up.

## Evidence

`internal/adapters/rest/reach_test.go`: a first connection that never comes and a later one that does, and the other way round, with one request at the server each time; none that comes; a connection whose handshake is not answered; a hundred requests whose connections come together, or as they are given up, each at the server once; the connections that lost, closed; a request that was sent and not answered, seen once.

Whether such failures end where they were counted is seen after the release, in the same kind of log.

## Consequences

A gap of up to about fifteen seconds is passed over inside one command, which then takes that long and says nothing of it. Where a server is slow to take connections, a client makes up to four instead of one. When a connection comes at the very moment that its request is given up, the server may see the headers of a request whose body breaks off, and then the request itself. It answers the first with a refusal and does nothing with it (`body_of` in `server/crates/brigade-server/src/http.rs`); a server that somebody else writes has to hold to that too, as the contract's section 1 has every request be one whole JSON document. A command fails after 17 seconds, where it failed after 10, when a server's address gives no answer at all.

The adapter for Supabase is as it was: Brigade is leaving it.

## References

Work item 801; decision `Brigade b3e1850f` on optional additions to the protocol; [BAP/1, 4.6](../protocol-v1.md#46-exit-codes-and-error-codes); [Ride out a network drop](../team-member/use/network-drops.md).
