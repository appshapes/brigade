# 0081. React on Slack with the workspace's own Brigade emoji, and with Slack's where it has none

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

When the Slack gateway has sent a person's message on to a session, its bot puts a reaction on that message. Since
2026-12-08 (work item 558) it was Slack's `robot_face`, chosen because every workspace has it. The owner, on 2026-12-25,
with the new logo in hand (work item 624): "I want it to be our branded B. … I want our branded B and not the robot
head."

A picture of one's own can be a reaction only as a custom emoji, which lives in one workspace under a name that somebody
there gives it. The gateway's app cannot add one: Slack's one method for it, `admin.emoji.add`, is for the administrators of
an Enterprise organisation. So most workspaces do not have the mark, and the gateway has to do something sensible in those.

Slack's reference for `reactions.add`, read on 2026-12-25, lists the error `invalid_name` as "Value passed for `name` was
invalid" and does not say what is answered for an emoji the workspace does not have. Of two pages by others that do say
it, one names `invalid_name` and the other `no_reaction`.

## Decision

- The bot reacts with the emoji named `brigade`. The name is fixed: there is no setting for it.
- When Slack says no to it, in whatever code of its own, the bot reacts with `robot_face` on the same message. When Slack
  takes that one, the workspace has no emoji `brigade`, and it is not asked for it again for ten minutes: until then the
  bot reacts with `robot_face` at once.
- When Slack takes neither, nothing is learned of the emoji. A request that got no answer, an answer that is not Slack's
  and one that asks for a pause are not followed by a second request.
- A reaction never decides whether a message is sent on: it comes after that, and its failure is dropped.
- This is the gateway of a Brigade server. The one of a Supabase project keeps `robot_face`: what is new for a gateway is
  built for the server's (ADR 0023).

## Alternatives considered

- **Look for the code `invalid_name`.** Lost: the reference does not say that it is the one, and if it were not, every
  workspace without the mark would have no reaction at all, and nobody would be told.
- **Ask Slack for the workspace's emoji** (`emoji.list`). Lost: it needs the scope `emoji:read`, so every installed app
  would have to be reinstalled by hand.
- **A setting with the emoji's name.** Lost: a team would have to know of it, set it in each gateway and restart, to have
  what the name alone gives. Whoever wants another picture gives that picture the name.
- **Ask for the mark with every message.** Lost: a workspace without it would cost one refused request with each message,
  for ever.

## Evidence

- The tests hold it against stand-ins for Slack, with `invalid_name`, with `no_reaction` and with a code
  nobody has seen: `server/crates/brigade-server/src/gateway/slack_in.rs`.
- Not seen: what Slack itself answers, in a workspace with the emoji and in one without. The owner's own workspace shows
  the first after the release that carries this.

## Consequences

- A team that adds nothing sees what it saw before, at the cost of one refused request every ten minutes in which somebody
  writes.
- Whoever adds the emoji sees it within ten minutes, with no restart and no reinstall.
- The two gateways' reactions differ from here on, and the page of each says which one its bot has.
- A workspace that has another picture under the name `brigade` sees that one.
- When a message cannot be reacted to at all, two requests fail where one did.
- Revisit if Slack lets an app bring its own emoji.

## References

- Work item 624 on the Brigade Board; work items 558 (`robot_face`) and 621 (the logo, ADR 0080); ADR 0023.
- `docs/project-owner/server/gateways.md`, "The bot's reaction"; `docs/project-owner/configure/slack-gateway.md`, "Fixes only".
- Slack: [reactions.add](https://docs.slack.dev/reference/methods/reactions.add),
  [emoji.list](https://docs.slack.dev/reference/methods/emoji.list),
  [admin.emoji.add](https://docs.slack.dev/reference/methods/admin.emoji.add),
  [Add custom emoji](https://slack.com/help/articles/206870177-Add-custom-emoji-and-aliases-to-your-workspace).
