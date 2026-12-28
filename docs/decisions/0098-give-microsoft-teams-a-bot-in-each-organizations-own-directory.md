# 0098. Give Microsoft Teams a bot in each organization's own directory, and speak its protocol in the server

- **Status:** Accepted; superseded in part by 0102
- **Date:** 2026-12-27
- **Supersedes:** none

## Context

The owner asked for a third gateway, for Microsoft Teams, with parity with Slack's where that can be had (work item 680). A
bot there has one address, and Microsoft sends every message for it to that address. Every organization that uses Brigade
runs a server of its own or keeps a Supabase project, and Brigade is leaving Supabase.

Microsoft's kits for bots are for C#, TypeScript and Python. The server is Rust. What a kit does is an HTTP protocol that
Microsoft documents: a signed request comes in, and a call with the bot's token goes out. A bot cannot ask where it is installed:
Microsoft says it once, when a person adds the app. A server from before a new kind of record refuses `state.json` when that kind is in it.

## Decision

- The gateway is part of `brigade-server`, beside the Slack and mail gateways, and nowhere else. No Edge Function is written.
- Each organization makes its own bot, in its own directory at Microsoft and for that directory alone. The server is
  configured with that one directory, and compares it with the directory of every request.
- The server speaks Microsoft's protocol itself, with no kit and no new crate. It checks a request's token with the code
  that checks the board's sign-in.
- The bot's token is sent only to the address that Microsoft signed in the request, and only when that is
  `https://smba.trafficmanager.net`. The code holds the name; another one is a change of the code.
- What the gateway keeps is in a file of its own, `<data>/gateway/msteams.json`: the thread rows, the credential of its
  membership, and for each person who added the app where they are reached, their name and their addresses, until Microsoft says that they no longer have it.
- Who a person is, is asked of Microsoft soon after they add the app, and never while its request waits for an answer; and again when a session writes to them by an address and the
  answer is older than a day.
- A session's text is escaped for the formatting that Teams reads, Markdown and HTML, and drawn as nothing but text.
- The machine's word is `msteams` (the configuration, the endpoint, the harness), because "teams" is ours already. People read "Microsoft Teams".
- The first step carries one way, from a session to a person in their chat with the bot. The app is offered for nothing else, and asks for no permission.

## Alternatives considered

- **One bot of ours for every organization.** Lost: every organization's messages would come to one server, ours, or each of
  their servers would hold the one secret.
- **A program beside the server, written with Microsoft's kit.** Lost: a second program and a second runtime to install and
  update for every operator, for some four calls in JSON.
- **A connection that the bot opens itself,** so that the server needs no public name. Lost for now: Microsoft has it as a preview, for
  trying things out, with a protocol of its own.
- **The rows in `state.json`.** Lost: a server taken back to an earlier version would not start until that file was mended by hand.
- **To look a person up in the whole directory.** Lost: it takes a permission over the directory, which an administrator has to grant,
  and Microsoft would still not let the bot write to somebody without the app.

## Evidence

- Microsoft's pages, read for work items 685 and 686: `docs/research/teams-gateway.md`. Its published keys, read on
  2026-12-27: 220 keys, each saying which channels it signs for, Teams among them as `msteams`.
- The tests hold each refusal against a stand-in for Microsoft with keys of the test's own, in
  `server/crates/brigade-server/src/gateway/msteams_in.rs`; with any one of the checks taken out, one of them fails.

## Consequences

- An operator has one more thing to make: a bot, its secret, which ends on a day Microsoft sets, and an app that an administrator lets in.
- A government cloud of Microsoft's has other hosts, and does not work until they are named in the code.
- If the file is lost, nobody can be written to until Microsoft sends something of theirs again.
- Revisit the public name when Microsoft's own-connection way leaves its preview.

## References

Work items 680, 681, 685 and 686; the plan, `.context/plans/teams-gateway.md`; the owner's decisions of 2026-12-27 on work
item 681; [ADR 0023](0023-start-a-new-team-on-a-brigade-server.md); [`docs/security.md`, section 14](../security.md#14-the-mail-and-slack-gateways).
