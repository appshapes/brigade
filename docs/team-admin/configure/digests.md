# Set up the digests

```json
"sync": { "folders": [".brigade"], "state": ".brigade/state" }
```

A project that names a **state folder** inside one of its synced folders, or the synced folder itself, has every
session of its checkouts keep one state entry there, `sessions/<session id>.json`, synced to every teammate's checkout by folder sync
([Set the folders to sync](sync-folders.md)): who the member is, the session's name, repository, branch and host,
when it started, last prompted and ended, its inbound policy, the commits its author made since it started (hash,
subject, the card number the subject starts with, time), the doing lines it published, and the notes and decisions
its model records on purpose ([Record notes and ask for decisions](../../team-member/use/notes-and-decisions.md)).
Nothing from a prompt or a transcript. From the folder, the team's own active sessions produce a **digest** for
every member who subscribed: the decisions waiting on that person and the meaningful contributions since their
last one, delivered through the team's Slack, Microsoft Teams or mail gateway, or to their own session. No manager node runs
anywhere, and no administrator names anyone: a subscription is the member's own act from their own session
([Subscribe to the digest](../../team-member/use/notes-and-decisions.md#subscribe-to-the-digest)). A quiet team
reports nothing.

## The rules

- `state` names one of `folders`, spelled exactly as the list spells it, or a clean relative path under one:
  `.brigade/state` under a synced `.brigade` is the usual shape, the entries riding the sync the folder already
  has beside whatever else the project keeps there. A `state` that is not a string, is empty, or is not a clean
  relative path (`.brigade/state/`, `.brigade/../x`, `/srv/state`) makes the whole `sync` member unusable
  (`state_invalid`); one that is neither a listed folder nor under one, too (`state_not_listed`): the session
  connects, without file sync, and says why. A plugin before 0.45.0 reads a state under a listed folder as
  `state_not_listed` and syncs nothing until that member updates
  ([What an update changes](../../team-member/update/what-an-update-changes.md)).
- The folder is a directory of the checkout: list it, or the synced folder it is in, in `.gitignore`. The entries are a few KiB each; a session's
  entry keeps the last 100 commits, 50 doing lines and 20 notes.
- **Several clones on one machine** share the folder through a link
  ([Sync folders, limits](../../team-member/use/sync-folders.md#limits)), ignored as `.brigade` with no trailing
  slash. A commit made in one clone and pulled into another is credited to the session whose clone made it, as
  HEAD's reflog there shows; one no session made (a pull request merged on the forge, or an entry from a plugin
  before 0.45.1) to every session that lists it.
- A member whose `sync` option is off shares no entry: the digest lists their sessions from the roster alone.
- **Retention.** A live entry stays while its session lives; an ended one 14 days; one whose machine never came
  back to end it 14 days after its last write; a decision 30 days after its close, and for good while open. Each
  machine prunes its own at session start, and any session's watcher prunes the folder hourly.

## What the file holds

```json
{"version": 2, "subscribers": [
  {"label": "rjae@example.com", "recipients": ["@rjae", "rjae@example.com"], "every": "24h", "only": "mine", "wait": "30m0s"},
  {"label": "Frank", "recipients": ["#eng-digests"], "at": "08:00", "tz": "America/New_York"},
  {"label": "dana@example.com", "recipients": ["dana@example.com"], "recipients_with_msteams": ["msteams:#checkout", "dana@example.com"]}
]}
```

`reports.json` in the state folder is the list of subscribers, each entry written by its own member's session
with `brigade report subscribe` and removed with `brigade report unsubscribe`: their roster label (the key: the
label the team holds for the member, which they joined with, and not the address their session's Claude account
has, where the two differ), their recipients in order of precedence, their period, their filter, and their wait. A recipient is a Slack handle or
channel, an email address, or one on Microsoft Teams, which says so (`msteams:@First Last`, `msteams:#channel`, `msteams:#Teams team/channel`,
`msteams:<address>`); left out, the member's label is the recipient when it is an address, as a roster
label is by default. Their digest and every decision addressed to them go to the first recipient a gateway on
the roster can carry: a handle or channel through the team's Slack gateway and no other; one on Microsoft Teams through
that gateway and no other; an address through the Slack gateway when the team has one, else through the Teams gateway,
which both find the person by their email, and else through the mail gateway. So in a team with mail and Teams an address
goes to Teams, and nothing changes for a team that has Slack. With no gateway on the roster, or no recipient at all,
they go to the member's own best session as a team message. `every` is a duration (`24h` when unset); `at` with
`tz` makes it daily at that time instead. `only: "mine"` lists only the decisions addressed to the member; the
contributions stay the team's. `wait` is how long a decision one of the member's own sessions asks them is held,
while they can answer it in that conversation, before it goes to their recipients (`10m` when unset, `0s` for at
once; [A decision for the session's own user](../../team-member/use/notes-and-decisions.md#a-decision-for-the-sessions-own-user)).
A plugin older than the one that added `wait` drops it when that member's `subscribe` rewrites the file, and the
ten minutes are in force again until the member sets it once more. **A plugin older than 0.74.0** takes every name and channel for Slack's. So whoever has
a recipient on Microsoft Teams has the whole list in `recipients_with_msteams`, which it does not read, and in `recipients` only the others.
A digest that such a session produces goes to those, or, when there is none, to the member's own address or session, and never to a Slack
channel of the same name. When it rewrites the file, for whichever member subscribes or unsubscribes with it, the ones on Teams are gone from
every entry until their members subscribe again. **The address rule:** an email address is written only when `git check-ignore`
says the folder is ignored (`brigade report subscribe` refuses otherwise), or, for a folder under a link, the link;
a name or a channel is written either way.

A `reports.json` written by 0.43 (`"version": 1`, one `manager` with the recipients and the period) keeps
reading as one subscriber; the first `subscribe` or `unsubscribe` rewrites it as version 2 and carries that
member's marker over. `brigade report configure` of 0.43 is gone: there is no administrator's verb.

`brigade report show`, inside a session, prints the digest the member would get now, the ad hoc report (`--to
<label>` prints another subscriber's). `brigade report send` produces and sends every subscriber's digest now,
or one subscriber's with `--to`, and their period starts afresh from it. What a digest holds and how it is
produced: [Record notes and ask for decisions](../../team-member/use/notes-and-decisions.md).

## What each machine writes

The hooks write the entry: session start creates it (and refreshes it on `/clear` and a resume), each prompt
stamps it and lists the new commits when HEAD moved (the one `git log` Brigade runs), session end records the
end. The canonical copy lives under Brigade's private state directory and every write projects it into the
folder, whole-file, so an entry a teammate's machine deleted comes back at the writer's next hook, and one writer
per file means the sync engine makes no conflict copy. A folder entry is a teammate's text to every reader: capped
and sanitised, never trusted as a fact.

## What this opens

Every teammate's machine holds every session's entry, as it holds every synced folder
([docs/security.md, section 12](../../security.md#12-file-sync)): the members' labels, session names, branch
names, commit subjects, doing lines and notes of the team, the decisions it asks, and the subscribers' recipients.
A decision's ask and a digest leave the backend through the gateway for Slack, Microsoft or a mail provider
([section 14](../../security.md#14-the-mail-and-slack-gateways)), or reach a member's session as a team message.
