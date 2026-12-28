# Rotate a leaked secret

Order matters:

```sh
brigade team rotate-secret --secret-file ~/brigade-<team>.secret   # the file is 0600; the old secret dies now
# the result's secret_version is the NEW version; the version before the rotation is that number minus one
# hand the new secret to every member you want to keep, over a password-grade channel
brigade team members --json                                         # the roster before the eviction, with each member's joined_secret_version
brigade team revoke-member --max-version <secret_version minus one>
```

- **Rotation alone revokes nobody.** Everyone already in stays in, which is what makes it safe to run first;
  members that are never revoked keep working through a rotation without noticing it.
- **The eviction** removes every member who joined at or below that version, except you, closes their sessions,
  and lets them come back with the new secret. It never bans; a specific principal is banned one at a time with
  `--principal … --ban`. `brigade team members --json` shows the version each member joined with, as
  `joined_secret_version` (from 0.53.0), so you can see who the eviction will remove before you run it.
- **A member who was put out comes back by one join**, `/brigade:join <path>` in a session or `brigade team join
  --secret-file <path>` in a terminal, with the new file, as the same member and under the label they had. Tell them
  to run it after the eviction: before it they are still members, the join answers `already joined` and changes
  nothing, and once they are put out they run it again. From plugin 0.72.0 the join asks the backend, because
  everything on their machine still says that they are joined, and its last line says `rejoined`; a session that was
  running attaches at its next prompt, or, where Brigade runs no watcher for it, when it is started again, and the
  join says which. On an earlier plugin the same join answers `already joined` and leaves them out: there they
  update first, or run `brigade team leave` and then the join.
- **The new secret is written to the file and nowhere else.** It is never printed, `--secret-file` is mandatory
  and must be an absolute path, or one that starts with `~/`, outside the repository, and if the file cannot be
  written after the rotation the secret is gone and the only fix is to rotate again.
- `rotate-secret` runs inside a session or in a terminal; the eviction runs in a terminal.
- Either one, run by a member who is not the administrator, is answered `unauthorized`, in the words `not an active member
  of this team`, which the backend gives everyone but the administrator; Brigade adds a line that says so
  ([Know where the authority lives](where-the-authority-lives.md#when-a-member-who-is-not-the-administrator-runs-one-of-its-commands)).
- **On a Brigade server that carries the gateways**, a gateway is a member that joined with the old secret, so
  the eviction removes it too. Give the new secret file to whoever runs the server before you evict
  ([Open the gateways](../../project-owner/server/gateways.md#after-the-join-secret-is-rotated)).
- **On a Supabase project that carries the gateways**, the mail gateway and the Slack gateway are members that
  joined with the old secret too, and the eviction removes them. Ask whoever installed them to run each
  installer again after the eviction, with the command they used before: it makes the gateway a member of the
  team again and gives it a session, and it needs no secret file
  ([the mail gateway](../../project-owner/configure/mail-gateway.md#running-it-again),
  [the Slack gateway](../../project-owner/configure/slack-gateway.md#running-it-again)). Until then the
  gateway carries nothing for the team.

Then [Hand out the secret](../create/hand-out-the-secret.md) again, to the members you kept.
