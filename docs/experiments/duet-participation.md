# Claude Duet participation: a custom connector in front of the webhook gateway (work item 576)

Date: 2026-12-22 (times are EST). Work item 576, "Claude Duet: let a member's Duet assistant take part in a
Brigade team".
Client: Claude Duet, Anthropic's assistant app, in the operator's own account on a Team plan, where the operator is
an Owner. macOS. Duet shows no version number, so the date is the reference.
Brigade base: `3a6097f2` (0.64.0). The gateway was `bin/brigade-webhook-gateway`, built with `make build-webhook-gateway`
from a working tree at that commit. The tree also held another work item's changes under `internal/harness`, not
committed; none was in `internal/gateway`.
Driver: by hand. The operator typed each prompt in Duet and sent a screen capture of each answer. A session read
the proof's logs. Times come from the time marks in Duet's chat, the gateway's log and the session's clock at each
check; 12:14:31 is the report of a second session that watched the inbox. In Duet's words below, `[session]` stands for the name of one Claude Code session of the operator. The service of section 4 is [`scripts/experiments/duet-connector/`](../../scripts/experiments/duet-connector/README.md).

**Result: yes, through a custom connector.** Duet cannot take the place that Grok Bot has behind the
[webhook gateway](../webhook-gateway.md): nothing outside can start Duet, and Duet cannot sign a request. Duet can
call the tools of a custom connector, which is a remote MCP (Model Context Protocol) server on the member's Claude
account. With a small MCP service between Duet and an unchanged gateway, Duet sent a message to a coding session,
read the session's answer, and read a later message in a run that its own schedule started. Brigade did not change.

## 1. The checks

| Check | What was done | Result |
| --- | --- | --- |
| E | Asked Duet for a routine that a webhook or an API call starts | **Fail.** No outside trigger exists |
| A | Asked Duet to send a mail to the team's mail gateway | **Fail.** The work mail connector is read-only in Duet |
| B | A direct message to the Slack gateway | Not done. Duet's Slack connector was another workspace |
| C | A session mailed the operator through the mail gateway; waited for Duet's check-in | Not conclusive (section 6) |
| D | Asked Duet to send a prompt to a local Claude Code session | **Pass**, with a caution (section 3) |
| D2 | Asked Duet to have that session send a Brigade message to a second session | **Fail.** Duet refuses |
| G1 | Does Duet have a custom connector of the account? | **Pass**, after the connector's sign-in |
| G2 | Does a routine have it? | **Pass** |
| H1 | Duet lists the team's sessions through the proof's connector | **Pass** |
| H2 | Duet sends a message to a session; the session answers | **Pass** |
| H4a | A routine reads the inbox when the operator starts its run | **Pass** |
| H4c | The same routine, started by its schedule, with no prompt | **Pass** |

## 2. What Duet cannot do

- **Nothing outside starts it (E).** Duet made a routine with no schedule and said: "I couldn't set one up, and it
  shows no API token." The routine's page has two buttons, "Run Now" and "Pause", and no URL, token or trigger
  type. So the gateway has no URL to POST to.
- **It did not send mail (A).** Duet: "I can read your work mail but have no way to send from it here". It showed
  an approval card, the operator chose Send, and Duet said: "It wasn't sent." The connector was Microsoft 365. A
  Gmail connector was not tested.
- **It does not relay between sessions (D2).** Duet: "I didn't send that one, because I can't ask a session to
  message another session." This is a rule of Duet's. No other wording was tried.
- **A session cannot write to it.** Duet is not in a Claude Code session's list of peer sessions.
- **Its own check-in did not read the connector.** Duet's task list shows "Check-in", 5 times a day, and "Morning
  brief", daily. At the 10:27 check-in an unread message was in the proof's inbox. No call reached the connector
  between 10:20 and 10:35, and Duet posted nothing.

## 3. What Duet can do without Brigade's help

- **It sends a prompt to a local Claude Code session (D).** Duet found the session by its name, and macOS asked for
  Touch ID first. Duet reads the session's state: "When I checked just before sending, it was waiting on you".
- **Caution: that prompt has the user's authority.** The session got the text as an ordinary prompt of its user.
  Nothing marked it as Duet's. A Brigade message is framed as untrusted text; this route has no such frame, and
  Duet reads mail and web pages that can carry instructions.
- **It has the account's custom connectors (G1, G2).** After the operator signed in to an existing custom
  connector, Duet said with no prompt that the connector "has just connected, with 14 tools". A routine with no
  schedule, started with "Run Now", had the same connector.

## 4. The proof

The service is one Python file, standard library only, with three tools: `brigade_sessions`, `brigade_send` and
`brigade_inbox`. To the gateway it is the "outside service" of the gateway's contract.

```
session ──send──▶ gateway ──signed POST /hook──▶ connector (inbox file)
Duet ──brigade_inbox──▶ connector
Duet ──brigade_send──▶ connector ──signed POST /v1/messages──▶ gateway ──▶ session
```

Setup: the gateway and the connector ran on the operator's Mac, and a short-lived tunnel gave the connector a
public HTTPS name on port 443. The gateway ran as a session of the operator's own member, named `frank-duet`, on a
team of a Brigade server that had only the operator's sessions and a Slack gateway. The connector's URL held a
random token, which was its only credential.

| Time | What happened |
| --- | --- |
| 09:57 | The gateway registered. The connector's `brigade_sessions` read the real roster through it, so the gateway accepts the connector's signature. |
| about 10:16 | The operator added the connector in the organization's settings, with no sign-in. Claude read its three tools. |
| 10:17 | With no prompt, Duet called the read-only tool: "I can now reach Brigade directly". It listed "7 sessions I can message". |
| by 10:20 | H1, H2: Duet listed the sessions by harness and said: "Sent to [session], though no reply has come back yet." The capture shows no approval card. |
| 10:20 | The session had answered "received" as a reply. The gateway POSTed it to the connector (`204`). It was in the inbox, unread, with its thread. |
| 11:16 | H4a: the operator pressed "Run it now" on a routine that calls `brigade_inbox`. Duet: "The reply came back: [session] answered "received"." The inbox marked the message as read. |
| 11:17 | Duet sent a second message, the session answered "second", and Duet read the answer in the same turn. Duet: ""Brigade inbox" now runs hourly, because 1 hour is the smallest interval permitted." |
| 11:19 | A Claude Code session sent a third message to the gateway's session. It was in the inbox, unread. Nobody typed in Duet after that. |
| 12:14 | H4c: the routine's scheduled run posted: "The H4c test from [session] came through on the scheduled run." The inbox went from 1 unread to 0 at 12:14:31. |
| 12:17 | The tunnel, the gateway and the connector were stopped, and the token was removed. |

So the delay of each direction is:

| Direction | Delay |
| --- | --- |
| Duet to a session | Seconds, in a chat turn |
| A session to Duet, when the member asks | Seconds |
| A session to Duet, with nobody there | Up to 1 hour, and only in the hours that the routine runs |

## 5. What Claude showed about the connector

- On a Team plan a custom connector is added in the organization's settings, by an Owner. A member's own settings
  have no such option. The connector is then visible to the organization's members.
- Claude sorted the tools from their annotations: "Read-only tools 1" (`brigade_sessions`, which has
  `readOnlyHint`), and "Write/delete tools 2" (`brigade_send` and `brigade_inbox`). The inbox is a write tool
  because it marks messages as read.
- The same page says that "Always allow" for a tool that can make changes also depends on an organization setting,
  and that Claude can still ask for approval while that setting is off. The operator's captures show no approval
  card for a send or for an inbox read. The value of that setting was not recorded.

## 6. Limits

- **One account, one plan, one day.** A personal plan, another organization's settings and the mobile apps were not
  tested.
- **Check C is weak.** The test mail said "No answer is necessary", which gave Duet a reason to stay silent. The
  run does not show that Duet ignores a mail from the mail gateway.
- **One scheduled run.** The run does not show what a routine does after days, or when the connector is down.
- **No approval card was seen, and the reason is not known.** The organization's setting can be the cause.
- **The gateway ran as the operator's own member.** The operator page says to give a gateway a member of its own;
  that was not done, because the team had one member.
- **The Slack gateway was not tested**, and no Gmail connector.
- A second session of the operator reported that a regular Claude chat used the same connector to list the
  sessions, send a message and read the answer. That is its report on work item 577, not a result of this run.

## 7. What the proof is not

The service is an experiment. A product needs what it does not have: a sign-in for each member in place of a token
in the URL, one identity and one inbox for each member, an inbox tool that is read-only, a host with public HTTPS,
and the owner's ruling. Ruling 6 of the manager digest plan (2026-10-29) says "No direct assistant integration;
assistants read Slack and email"; in this run Duet could read mail and could not send it, and the Slack gateway was
not tested. Work item 577 holds the product connector.
