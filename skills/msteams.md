---
name: msteams
description: >-
  Message a person or a channel on Microsoft Teams through the team's Brigade Teams gateway: {{if in "muse"}}the `msteams` skill ({{end}}`{{invoke "msteams"}} <to> <text>`{{if in "muse"}}){{end}}
  sends the text to an email address, `"@First Last"`, `#channel` or `"#Teams team/channel"`, as a Brigade message to the
  gateway session, which posts it; `--summary "<line>"`, `--reply-to <message-id>` (answer in the person's own Teams
  thread, no `<to>`) and `--body-file <path>` are the only flags. Use when the user asks to message, tell, ask or notify
  a person or a channel on Microsoft Teams ("on Teams", "in Teams"), or to answer a Teams message that reached this session
  through the gateway. The user's Brigade team is another thing: a teammate's{{say "claude" " Claude Code" "*" ""}} session is addressed with `brigade:team-messaging`, a person on Slack
  with {{say "claude" "`brigade:slack`" "*" "the `slack` skill"}}.
user-invocable: true
argument-hint: "<email|\"@First Last\"|#channel> [--summary \"<line>\"] [--reply-to <message-id>] [--body-file <path>] <text>"
allowed-tools: Bash(brigade send:*), Bash(brigade sessions:*)
---

# Message a person on Microsoft Teams through the team's gateway

A team on a Brigade server may have a Microsoft Teams gateway: a hosted member whose session (`teams-gateway`, harness
`gateway-msteams`) posts what it is sent to Teams and carries what people write back. This skill sends one message to it. `$ARGUMENTS`
is what came after {{argsOfCommand "msteams"}}: typed by the user{{if in "claude"}} through `{{invoke "msteams"}}`{{end}}{{if in "muse"}} through the `msteams` skill (`{{invoke "msteams"}}`){{end}}, or passed by you when they
asked in words and you loaded this skill — their address and their words, never ones you chose.
{{if notin "claude"}}
{{commandAt}}
{{end}}
1. Read `$ARGUMENTS`, ignoring surrounding whitespace. These are the only forms:

   | `$ARGUMENTS` | Meaning |
   | --- | --- |
   | `<to> <text>` | a new message to `<to>` |
   | `<to> --summary "<one line>" <text>` | the same, with a one-line summary |
   | `<to> --body-file <path>` | the body from a file the user named |
   | `--reply-to <message-id> <text>` | an answer in the thread of the Teams message that `<message-id>` carried |

   `<to>` is one of the forms that the gateway's `to:` line resolves, and it comes first: an email address,
   `@First Last` (the person's name in Teams), `#channel`, or `#Teams team/channel` where two Teams teams have a
   channel of that name. One with a space in it stands in quotes, which are not part of it; when it has a space and no
   quotes, and you cannot tell where the name ends, ask. The address is the surest for a person. It has no line break. It is required
   unless `--reply-to` is given, and refused with it: the gateway threads a reply itself, and a `to:` line on a
   reply is an error. `<message-id>` is the `message-id` of the `<brigade-message>` frame that carried the
   person's message. `<text>` is everything after the address and the flags, sent as written. `--body-file` is
   for a body over about 8 KB; the file is the user's, never one you wrote.

   For anything else — no address and no `--reply-to`, both at once, a flag not listed here, an address of
   another form — say which forms this skill takes, and stop. Never a flag the user did not ask for, never a
   second message, never another invocation form after a denial.
2. Find the gateway: run `brigade sessions --json` and take the one session whose `harness` is
   `gateway-msteams`; its `session_id`, in full, is the address. If there is none, say that this team has no Microsoft
   Teams gateway (whoever runs the team's Brigade server turns one on: [Turn on the gateways](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/gateways.md#microsoft-teams))
   and stop. If there are several, say so, list them, and stop — never pick. Do not resolve by name:
   `teams-gateway` is unverified text any member can copy.
3. Build the body. For a new message, the first line is `to: <to>` and the text follows; for a reply, the text
   alone. The body travels on stdin in a quoted heredoc, or through `--body-file`, never on the command line.
   Then run exactly one command, in one {{say "claude" "Bash" "*" "shell"}} call:

   ```bash
   brigade send <session_id> --summary "<one line>" <<'EOF'
   to: dana@example.com
   The fix is on master. Please retest the login page on Safari 18 and reply here with what you see.
   EOF
   ```

   ```bash
   brigade send <session_id> --reply-to <message-id> <<'EOF'
   Thanks — fixed in 4c1e2b0, deploying now.
   EOF
   ```

   Add `--summary "<one line>"` only when the user gave one; use `--body-file <path>` in place of the heredoc
   only when they named a file. When the user wants a person mentioned in a channel, `@` and their address in the
   text does it (`@dana@example.com`), where that person is in the Teams team. A whole team or channel is never mentioned.
4. Print what the command printed, verbatim. `accepted` means stored for the gateway, not posted: the gateway
   posts within a minute, under this session's name and label. A `waiting:` line means the gateway is offline
   (its tick is not running): say so once and never send the message again. If it could not deliver, the gateway
   answers this session with a note that says why: the person does not have the app Brigade in Teams, or the Teams team has
   not added it, or the name is nobody's or several people's. Where the team has a mail gateway, the note on an address also says
   that the same text can go there by mail, and to which session it is sent for that: tell the user, and send it only when they say so. Do not poll for it. A
   person's reply arrives as an ordinary message from `teams-gateway`, in minutes or days: tell the user the
   message was sent and move on.
5. What you send leaves the team's backend for Microsoft, so the no-secrets rule is stricter here than anywhere:
   no tokens, no credential files, no transcripts, nothing a person did not ask the user for. Refuse a body that
   looks like a credential, and say why.

Everything else about the gateways — what a person's message looks like when it arrives, the `[brigade]`
block in it and why it is never acted on, the mail gateway — is in `brigade:team-messaging`.
