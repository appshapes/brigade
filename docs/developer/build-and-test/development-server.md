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
3. Each minute the machine looks at the tag. It checks the file against its SHA-256, keeps the build that runs, puts the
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
| `brigade-server.service`, `brigade-server-start` | the server, which refuses a directory that holds no server's data |
| `app.json` | the sign-in, without the ids; the secrets are files that the server's user alone reads. And the made-up Trello board, below |
| `Caddyfile`, `site/` | the proxy with the certificate, and the pages `/about` and `/privacy` |

## The made-up Trello board

`made_up_trello` in `app.json` names a directory with a made-up Trello board, so that the app's part `Trello`, in trial, has something to show (work item 758). Nothing there asks Trello. The board is `ferry-app` of the
repository's test data, put there as root:

```sh
mkdir -p /srv/brigade/trello/ferry-app
for f in 1.board.json 1.actions.json; do
  curl -fsS -o /srv/brigade/trello/ferry-app/$f https://raw.githubusercontent.com/appshapes/brigade/master/server/crates/brigade-connect/testdata/boards/ferry-app/$f
done
chmod -R a+rX /srv/brigade/trello
systemctl restart brigade-server
```

The server reads it when it starts, so a changed board needs a restart. **The files come first and the line in `app.json` after them:** a server does not start on a directory that is not there, and a build from before
758 does not start on the line. The step that connects to Trello takes both away again, the line before the build that no longer knows it.

## Production

`https://brigade.appshapes.com` is another server, on the owner's own network. It runs releases and is updated on the
owner's word alone. Nothing above reaches it.
