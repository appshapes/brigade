# 0109. Keep recipients on Microsoft Teams apart, and send an address there before mail

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

A digest, the question of a decision and a comment for one person go to the recipients that a member wrote for themselves with `brigade report subscribe` (work item 690). They stand in `reports.json` in the team's
state folder, which every teammate's machine has. Any of the team's sessions may be the one that produces a digest, so the file is read by whatever version of the plugin a teammate runs.

Until now a recipient's shape said where it is: `@name` and `#channel` were Slack's, an address went by Slack where the team has it and else by mail. Microsoft Teams has names, channels and addresses too. A plugin
before 0.74.0 would take `#general` on Teams for Slack's, and post the digest there. It reads `msteams:dana@example.com` as an email address. When it writes the file, for whoever subscribes or unsubscribes with it, it
writes back only the members it knows.

## Decision

- A recipient on Microsoft Teams says so: `msteams:` and then what the gateway's `to:` line takes, such as `msteams:@Dana Reed`, `msteams:#checkout`, `msteams:#Engineering/checkout` or `msteams:dana@example.com`. It goes through the Teams gateway and no other.
- `@name` and `#channel` stay Slack's, also in a team that has no Slack.
- The subscriber's own order comes first. For a plain address it is Slack, then Teams, then mail, among the gateways that the team has running.
- Whoever has a recipient on Teams has their whole list, in its order, in `recipients_with_msteams` in the file. `recipients` holds the others only. A plugin that knows the first member reads it in place of the second.
- What an older plugin's rewrite drops is dropped: the member subscribes again. The page says so.

## Alternatives considered

- **Teams' recipients among `recipients`, with the prefix.** Lost: an older plugin takes `msteams:` and an address for a mail address, and sends mail to it.
- **A plain `#channel` goes to Teams where the team has no Slack.** Lost: the same file would mean two things, and an older session beside it would still look for Slack. A team that turns on Slack later would have its digests move.
- **A file of its own for Teams' recipients, which an older plugin never touches.** Lost: it survives an older plugin's rewrite, but then two files can disagree, about somebody who changed their subscription with the older plugin, and in the minutes in which one of them has come over and the other
  has not. Rules for that would cost more than subscribing again.
- **An address goes by mail before Teams,** so that a team with mail notices nothing when it turns on Teams. Lost: the address is most often a member's own label, and somebody who turned on a chat for the team means to be reached there, which is why Slack comes before mail (the owner, 2026-10-29).

## Evidence

The tests hold what an older plugin reads in the file and writes back. That a plugin of 0.73.0 itself does no harm beside this was tried with its released program: see the log's row for work item 690.

## Consequences

- A team whose Slack gateway runs notices nothing. While that gateway is offline, an address that went by mail goes to Teams, in a team that has that gateway too.
- In a team with mail and Teams, a digest that went by mail goes to Teams from the first session with the new plugin on. Whoever does not have the app there is not reached by it, and the session that sent it is told, with the mail gateway's session to send the same text to. Brigade does not mail it by itself. Nobody can say "by mail only" of an address; somebody who wants that would make us
  revisit this.
- While older and newer plugins work side by side, a digest for somebody with recipients on Teams alone goes there or to their own address or session, depending on which session produced it. It never goes to a channel of the same name on Slack.
- A decision that went out by Teams has `sent: "msteams"` in its file. An older plugin does not know the word and reads the decision as one that did not go out: where the question was held for the asker's own user first, its digest says that it was asked in the conversation.

## References

Work items 681 and 690. [The digests' page](../team-admin/configure/digests.md) states the rule. [ADR 0102](0102-carry-what-a-person-writes-on-teams-once-and-tell-them-what-became-of-it.md) has the gateway.
