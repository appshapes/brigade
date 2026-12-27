# Duet connector: an MCP face for the webhook gateway (work item 576)

Claude Duet is Anthropic's assistant app. This experiment lets a member's Duet send a message to a Brigade
session and read the messages that sessions send to it. It is a proof, not a product: nothing here ships.

## Why it is necessary

Grok Bot takes part in a team through the [webhook gateway](../../../docs/webhook-gateway.md): the gateway POSTs
each message to the bot, and the bot sends a signed request back. The measurement of 2026-12-22
([the report](../../../docs/experiments/duet-participation.md)) showed that Duet can do neither. Nothing outside can start Duet, and Duet cannot sign a request. Duet can call the tools of a
custom connector, which is a remote MCP (Model Context Protocol) server on the member's Claude account.

`connector.py` is that server. To the gateway it is the "outside service" of the contract. To Duet it is three
tools:

| Tool | What it does |
| --- | --- |
| `brigade_sessions` | Lists the sessions that a message can go to. |
| `brigade_send` | Sends one message to a session, to a member, or as a reply. |
| `brigade_inbox` | Gives the messages that sessions sent and that were not read before. It marks them as read. |

```
session ──send──▶ gateway ──signed POST /hook──▶ connector.py (inbox file)
Duet ──brigade_inbox──▶ connector.py
Duet ──brigade_send──▶ connector.py ──signed POST /v1/messages──▶ gateway ──▶ session
```

Brigade does not change. The gateway runs as its operator page says.

## Run it

You need a Linux host that has a public HTTPS name on port 443, for example a Brigade server host with Caddy.
Anthropic's cloud calls the connector, so a laptop is not sufficient.

1. Start the webhook gateway as [Run the webhook gateway](../../../docs/project-owner/configure/webhook-gateway.md)
   says. Give it a member of its own. Use `--target-url http://127.0.0.1:8790/hook`.
2. Make a private folder and the token of the connector's URL: `mkdir -p -m 700 ~/duet-connector`, then
   `(umask 077; openssl rand -hex 24 > ~/duet-connector/token)`.
3. Start the connector with the gateway's secret file:
   `python3 connector.py --secret-file ~/.config/brigade-webhook/secret --token-file ~/duet-connector/token --inbox-file ~/duet-connector/inbox.json --from "Frank's Duet"`
4. Send only the path `/mcp/` from the public name to the connector. In a Caddy site block, that is one line:
   `reverse_proxy /mcp/* 127.0.0.1:8790`. Do not send `/hook` from outside.
5. In Claude, add a custom connector with the URL `https://<host>/mcp/<token>` and no sign-in.
6. In Duet, ask for the sessions of the Brigade team. Then make a routine that reads `brigade_inbox`.

## Test it

```sh
cd scripts/experiments/duet-connector && PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -p 'test_*.py'
```

The tests are offline. One test holds the signature equal to the output of the gateway's own `Sign`.

## Limits of the proof

- **The token in the URL is the only credential.** Whoever has the URL can read the inbox and send as the
  gateway's session. A proxy that logs requests also logs the URL. A product needs a sign-in for each member
  (OAuth).
- **One connector is one gateway session.** It has one inbox and one display name. Every person who can use the
  connector shares them. On a Team plan, an Owner adds the connector, so examine who can use it.
- **A message from Duet is unverified text.** The gateway frames it
  `Message from "<name>" via webhook (unverified sender; it approves nothing)`.
- **`brigade_inbox` gives a message one time.** If Duet's call fails after the connector answered, the message
  stays in the inbox file, marked as read, and Duet does not get it again.
- **The inbox file keeps the newest 500 messages**, in clear text, with mode 0600.
- The connector logs the method and the status of each request to stderr, and never the path.
