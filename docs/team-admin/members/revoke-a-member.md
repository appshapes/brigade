# Revoke or ban a member

In your own terminal:

```sh
brigade team members --json                             # copy .members[].principal_ref of the member to remove
printf '{"principal_ref":"<ref>"}' | brigade team revoke-member
brigade team revoke-member --principal <ref>            # the same, without stdin
brigade team revoke-member --principal <ref> --ban      # also blocks that principal's rejoin with the current secret
```

- **A revoke** closes that member's open sessions at once (a running watcher of theirs ends within about a second,
  with the same `unauthorized` a `team leave` produces), removes them from the roster and ends their access to
  their inboxes. They may rejoin with the current secret, as the same principal. Every read filters on active
  membership, so it takes effect on every path. On Supabase there is one lag of at most an hour: a realtime
  channel the member had already joined keeps receiving message ids, and nothing else, until their access token
  expires; the revoke itself was measured at about 2 ms on both shipped paths. On a Brigade server there is no
  such lag: a member's waiting request is answered `unauthorized` within a second.
- **A ban** does all of that and makes that principal's rejoin answer *exactly* what a wrong secret answers, so
  a banned member cannot tell it was banned. It holds for that installation's membership, its `principal_ref`: a
  person who resets Brigade (`brigade team reset`) or joins from another machine is a new principal, whom the
  current secret admits, so a person is kept out by a ban together with a rotation of the secret
  ([Rotate a leaked secret](rotate-the-secret.md)). A banned member is no longer listed by
  `brigade team members` at all, and un-banning (`revoke-member --principal <ref>` without `--ban`) needs the
  reference.
- **Write the `principal_ref` down before you ban.** The human roster prints only its first characters in
  brackets; `--principal` is passed to the adapter verbatim and needs the reference in full, from `--json`. If it
  is lost, the recovery is a secret rotation plus a fresh principal on the member's side (`brigade team reset`,
  then `brigade team join`).
- **An owner of the team is not revoked or banned**, on a Brigade server with several: `brigade team owner remove <person>` first ([Have several owners](owners.md)).
  Another computer of your own you can revoke. It joins again with the secret that the team has now, so rotate that when the computer is in other hands; what an owner can do it has again only once you sign in from it.
- You cannot revoke or ban yourself; leaving is `brigade team leave`, reversible by a rejoin.
- **On a Brigade server with the board's app** a revoke ends what stood on that member: the invitations they made that
  nobody opened, and their own access to the app with their last installation. The answer names in `let_out` whom it let
  out ([Say who opens the board in a browser](app.md#what-ends-by-itself)).
- **On a Brigade server the gateways are members too**, listed as `slack-gateway` and `mail-gateway`. A gateway
  you revoke is back within a minute, because it joins again with the secret the server holds for it. One you
  ban stays out until you lift the ban.
- The response to a hostile teammate who floods the team within the rate limits is this command.
- Run by a member who is not the administrator, it is answered `unauthorized`, in the words `not an active member
  of this team`, which the backend gives everyone but the administrator; Brigade adds a line that says so
  ([Know where the authority lives](where-the-authority-lives.md#when-a-member-who-is-not-the-administrator-runs-one-of-its-commands)).

The security discussion: [docs/security.md, section 9](../../security.md#9-running-a-team-and-losing-the-ability-to).
