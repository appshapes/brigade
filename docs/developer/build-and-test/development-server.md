# The development server

`https://development-brigade.appshapes.com` runs what is on `master`, before a release. It is AppShapes' own, on one
machine at AWS, apart from production in everything: its data, its creation token, its sign-in registrations and its
certificate ([ADR 0111](../../decisions/0111-let-the-development-server-take-masters-builds-from-the-registry.md)).

## What may be on it

Made-up teams alone, and made-up people, except those who sign in to test it. Nothing of the team's board, no copy of
production's data and none of its secrets. Nothing on it is kept: there is no nightly copy, and it may be started empty at any time. It has no gateways,
so nothing on it writes to Slack, Microsoft Teams or a mailbox.

## Who signs in to its app

Whoever has a link from a session on a team there, as on every Brigade server. Any Microsoft account will do, from work,
school or at home, and any Google account: the Google app is in testing, but Google holds an app to its testers only
when it asks for more than a name, an address and a profile. The two registrations are development's own: production's
are never used there, nor these on production.

## Which commit it runs

```sh
curl https://development-brigade.appshapes.com/build
curl -X POST -H 'content-type: application/json' -d '{}' https://development-brigade.appshapes.com/v1/info
```

`/build` has four members: `running`, the build that answers; `tried`, the last one the server took; `result`, which is
`running`, `went back` or `down`; and `at`, when that was. A build calls itself `<version>-dev+<commit>`: the version in
`server/VERSION`, which is the last release's until the next is cut, and the first 12 characters of the commit. The same
text is the `version` in `/v1/info`. A release never carries `-dev`.

## How a commit gets there

1. `ci.yml` ends green on a push to `master`. That starts `deploy-development.yml`.
2. The workflow takes the newest commit of `master` that `ci.yml` is green on, builds the server for linux/amd64, and
   pushes it as `ghcr.io/appshapes/brigade-server:development`. **That tag is not a release.** It is one file with no
   system around it, it is replaced by every push, and nobody but this server should run it. The releases' tags and
   `latest` are not touched, though the package's page may show `development` as the newest upload.
3. Each minute the machine looks at the tag. It takes a build once and never a second time, because now and then the
   registry still names an old one. It checks the file against its SHA-256, keeps the build that runs, puts the
   new one in its place and restarts the server. When the new one does not answer within a minute and a half, it goes
   back to the one before.
4. The workflow reads `/build` until it names the commit.

The app is part of the server's binary, so it comes with it. The Go binary and the packages do not go there: try those
from your checkout.

## When the run is red, or has a warning

| What you see | What it is | What to do |
| --- | --- | --- |
| `build` is red | the commit does not build as a release would, or a crate could not be fetched | mend it; it is the pushing work item's. For a crate, run the job again |
| `took <version> and it did not answer (went back)` | this build does not start on what the build before it wrote, or not at all | mend it. When the data's shape was changed on purpose between two releases, start the server empty: it then starts this build |
| the same with `(down)` | the build before does not start either | the same |
| `the registry refuses this workflow` | the package's access was changed | the owner's to put right |
| a warning that the registry took no build, or that GitHub named no green run | one of them did not answer | run the workflow again: `gh workflow run deploy-development.yml` |
| a warning that the server says nothing of the build | the name, the proxy or the machine | look at `/build`, then at the machine |

## On the machine

It is reached with AWS's Session Manager; there is no SSH, and only port 443 is open. The owner's notes say how. What
runs there is in `server/development/`, and a change to one of these files is put there by hand:

| File | What |
| --- | --- |
| `brigade-follow`, `.service`, `.timer` | step 3 above. `journalctl -u brigade-follow` says what it did. To keep the machine as it is, stop the timer |
| `brigade-start-empty` | `brigade-start-empty yes` starts the last build taken, also one that the server went back from, on a new, empty directory. The old one is kept once, as `/srv/brigade/data.before`. [Tell first](../../agent/repository/releasing.md#the-rules-of-each-stage): real people have a place there |
| `brigade-server.service`, `brigade-server-start` | the server, which refuses a directory that holds no server's data. It reaches the machine's address, where it gets the role's pass for the bucket, so it can do whatever the role may: that bucket, and Session Manager for this one machine. A machine with a real team's data should have a [role for the bucket alone](../../project-owner/server/run-the-server.md#files-in-an-s3-bucket) |
| `/etc/brigade-server/files`, on the machine alone | one line, where the files of the work items are, as [`--files`](../../project-owner/server/run-the-server.md#files-on-work-items) takes it. With a bucket there, `brigade-start-empty` leaves the old teams' files in it |
| `app.json` | the sign-in, without the ids; the secrets are files that the server's user alone reads. And the accounts at Trello and at Jira, below |
| `Caddyfile`, `site/` | the proxy with the certificate, and the pages `/about` and `/privacy` |

## Its account at Trello

`trello` in `app.json` names the account that this server has at Trello, `Brigade (sync)`, with its key and its token in two files beside the client secrets, and the app's secret in a third, with which Trello signs its calls to `/app/heard/trello` here (work item 760). The account is there for the tries of the
Trello sync alone (roadmap item 754). It is a guest on one made-up board, `Ferry app`, and is added to no board of a real team. The token may write, for the steps that come; today's server only asks, and tells Trello for which boards to call it.
Many teams are on this server, so a team is offered `Ferry app` once it stands there with a list that has the name the app gives that team's owner ([Whose board it is](../../project-owner/server/trello.md#whose-board-it-is)). A person makes the list, in an account that is an
admin of the board.

`brigade-server --check-trello --app-config /etc/brigade-server/app.json`, as the server's user, says whether Trello takes the two, and for how many boards it calls ([the operator's page](../../project-owner/server/trello.md)).

## Its account at Jira

`jira` in `app.json` names a made-up Jira site, and the id of this server's account there; the secret is in a file beside the others. The account is there for the tries of the Jira sync alone (roadmap item 754, work item 834).
It may only read, and it is on no site of a real team. So nothing goes to Jira from here. For the tries of that (work item 837) it needs an id that has the right `write:jira-work` too, and `"write_back": true` beside it in `jira`. That setting is for the tries on this server until work item 838 is there, and no team is to be offered the yes with it. So no page for operators names it.
Every team on this server can find **Jira** under **In trial**, and a space comes to a team once its code stands in the space, where [the operator's page](../../project-owner/server/jira.md) says.

`brigade-server --check-jira --app-config /etc/brigade-server/app.json`, as the server's user, says whether Jira takes the id and the secret.

## A new line in `app.json`

A build that does not know a line of `app.json` does not start, and the machine goes back to the one before. So a new line goes in after the build that knows it, and one that a build knows no more goes out before it.

## Production

`https://brigade.appshapes.com` is another server, on the owner's own network. It runs releases and is updated on the
owner's word alone. Nothing above reaches it.
