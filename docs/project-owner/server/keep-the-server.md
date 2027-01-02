# Keep the server

## Back it up

Everything the server knows is in its data directory: the log, the snapshots, from 0.11.0 each team's board in
`boards/`, the key the log is sealed under,
with `--tls-self-signed` the certificate every team file pins, with the gateways on, their own records in
`gateway/`, and from 0.76.0, where a team brought its board from Trello, what tells the server which cards changed, in `trello/`.
That last one alone can be lost: each board is read whole once then. From 0.77.0 the files on the work items are there
too, in `files/`, unless [`--files`](run-the-server.md#files-on-work-items) names another folder.

```sh
sudo systemctl stop brigade-server
sudo tar -C /var/lib --sparse -czf brigade-server-$(date +%F).tar.gz brigade-server
sudo systemctl start brigade-server
```

Keep `--sparse`. The log's files are mostly empty space that takes no room on the disk: the directory of a server with
one small team took 116 KB there and was 129 MB to a plain copy. A copy made without it fills that much when it is put
back.

Copy the directory with the server stopped: a copy taken while it runs is not one the server is known to start
from. The boards' files, the snapshots and the log belong together: a copy of the whole directory is one the server
starts from, and a part of it is not. Keep the copy where only the server's operator can read it. It holds every
message, every team's board, each member's credential in hashed form and the certificate's key.

**With files on the work items** the lines above still copy everything, and the server is down for as long as that takes. A
file that is there never changes, so it need not wait for the stop. Leave the folder out of the first copy, and bring it
up to date afterwards, with the server running:

```sh
sudo systemctl stop brigade-server
sudo tar -C /var/lib --sparse --exclude=brigade-server/files -czf brigade-server-$(date +%F).tar.gz brigade-server
sudo systemctl start brigade-server
sudo rsync -a /var/lib/brigade-server/files/ <where your copies are>/brigade-server-files/
```

In that order, and without `--delete`: every file that the copied board names is then in the second copy, because the server
deletes none before 30 days are over. A folder that `--files` names outside the data directory is in no copy of the
directory: copy it in the same way. A [bucket](run-the-server.md#files-in-an-s3-bucket) is in none either, and a copy of it is yours to set up.

## Hear when a copy fails

A copy nobody checks fails unseen. Take the copies on a timer, pull them to a second machine, and let that
machine tell you when a pull fails. The news leaves from the second machine and never through the server: when
the server's machine is down, the copy fails and the server cannot carry it.

1. The pull is a unit on the second machine that a timer runs. It ends in failure when the newest copy it holds
   is older than the copies' period allows, 26 hours for a nightly one.
2. A drop-in names the unit that runs when the pull fails:

   ```ini
   # ~/.config/systemd/user/<the pull>.service.d/tell.conf
   [Unit]
   OnFailure=<the notice>.service
   ```

3. That unit posts one line to an incoming webhook of the Slack app you already have for the gateway
   ([One app for the server's notices too](gateways.md#one-app-for-the-servers-notices-too)): that the copy failed, on
   which machine, and the last line the failed pull wrote. A server without the Slack gateway needs an app for the
   webhook alone: at <https://api.slack.com/apps>, Create New App, From scratch, pick the workspace, and then the same
   steps. The webhook's address is the first line of a file that you make and only you can read. It is a secret, so it
   reaches `curl` on standard input and never on a command line:

   ```sh
   printf 'url = "%s"\n' "$(head -n 1 "$address_file")" |
   	curl -fsS -m 20 -o /dev/null -X POST -H 'Content-Type: application/json' --data "$json" -K -
   ```

Start that unit once by hand, `systemctl --user start <the notice>.service`, so that you have seen its line arrive.
With no address in the file the unit says so in its journal and ends well, so it can be in place before the
webhook exists. What this does not cover: a second machine that is itself down tells nobody.

## What is lost with the disk

There is one instance and no standby, so the data directory and your copies of it are all there is.

**With no copy:** every team on the server, with its members, sessions and messages. A new server is then a new
backend: the Team Admin creates the team again and every member joins again.

**With a copy:** put it back as the data directory, with its owner and modes, and start the server with the same
options, as in [Move it](#move-it). The teams return as they were when the copy was taken. A member who had
joined by then is a member again under the credential their machine holds, and sessions register again as they
start. What happened after the copy is gone: the messages, a member who joined since, who joins again, and a
join secret rotated since: the earlier one joins again, so rotate it again. A team's board is as it was at the copy
too, and the machines of its members have what came after: from the plugin that exchanges the board with the server,
their sessions push it again by themselves.

**When teams put new work on Trello,** the copy does not know the cards that were made after it. Work from before the copy can then get a second card, and a card that was made since comes back as a new work item. The server makes cards as soon as it starts, so pausing a board comes too late. Do this in its place:

1. Take `trello` out of the app's file ([Let teams bring their board from Trello](trello.md)), and start the server on the copy. It makes no card then.
2. Ask each team to start a session on the machines that they worked on last. Those machines give the server what was written after the copy, and with it which work item has which card. Wait until work from after the copy is on each team's board again.
3. Put `trello` back into the file and start the server again.
4. Ask each team to look at its board on Trello. What no machine had, such as work that was written in the browser while nobody had a session, can be there twice now: archive one of the two cards.

**The files on the work items.** Put their folder back as well when your copies have it apart: `files/` in the data
directory, or the one that `--files` names. Without it the server does not start, and says which folder it wants. Only a copy
from before the first file starts on an empty one. When you
put back a copy of the data directory and the files are still on the disk, leave them there: do not delete `files/`, but
move it into the directory that you put in place. If they are lost, the line it ends with says what to delete so that it
starts without them. The work items then still say which files they had. Files in a bucket need nothing here: the server finds them there.

A file that was removed about 30 days before the copy was made can be deleted in the first night after you put both back from that copy, even
if somebody had taken it onto its work item again since. The copy still has it. Stop the server, unpack the copy's `files/` elsewhere, bring back
what is missing with `sudo rsync -a --ignore-existing <the copy's files>/ /var/lib/brigade-server/files/`, and start the server. What no work item
has goes again after 30 days.

**A board's file that is damaged.** The server holds each file in `boards/` against the newest snapshot at a start, and
ends with status 1 at one that does not match: `the board file <file> does not hold what the snapshot says of it: …`.
It starts on no half board. Put a copy of the whole data directory back, as above.

**What a copy of the data directory does not hold.** These files live outside it. Keep a copy of each where you
choose, or place them again after a loss:

| File | Named by | After a loss |
| --- | --- | --- |
| The certificate and its key | `--tls-cert`, `--tls-key` | The same files, or a new certificate for the same name. A certificate made by `--tls-self-signed` is in the data directory and returns with the copy. |
| The creation token | `--create-token-file` | Any new value, given again to whoever creates teams. |
| The gateways' configuration | `--gateway-config` | Written again ([Open the gateways](gateways.md)). |
| The sign-in's configuration and its client secrets | `--app-config` | Written again, with a new secret made at the provider ([Let people sign in to the board](sign-in.md)). |
| Each team's join secret | `join_secret_file` | The file the Team Admin has. |
| Slack's bot token and signing secret | `bot_token_file`, `signing_secret_file` | Copied again from the Slack app's pages. |
| The Teams bot's secret | `app_secret_file` | A new one from Microsoft ([Microsoft Teams](gateways.md#microsoft-teams)). |
| The mail provider's key | `api_key_file` | A key from the provider. |
| The mail webhook's secret | `webhook_secret_file` | From the provider. One that does not show a webhook's secret again needs a new webhook at the same address. |

So do the service's unit and the configuration of anything that stands in front of the server. A gateway's own
membership is in the data directory: with the copy back and these files in place, the gateways return as the
members they were.

## A server and plugins of different versions

You update the server, and each member updates their own plugin, on days of their own. Any order works: a session asks
the server what it can do and uses that.

**A server from 0.11.0 on works with every later plugin.** That is promised: a plugin is released only after its tests have passed on
0.11.1 and on the last released server, and a server only after the last released plugin's have. With an older server
messages go on working, and that is no promise.

What an update brings depends on which side has it:

| Updated | Brings |
| --- | --- |
| the server | the board's app, the sign-in, the gateways and what the server keeps of a message: to every team at once, whatever plugin its members have. From 0.11.0 on it also keeps the teams' boards, for each member whose plugin is newer than 0.65.0, from their next session on |
| a member's plugin | the `brigade` commands, the skills, what a session says and how it takes messages: to that member's sessions alone |

A command that needs more than the server has says so, and which version brings it. On a server before 0.11.0 a team's
board is shared by file sync alone; where a machine has no `syncthing` for it, the session's start line and every board
command say that the board is on that machine alone.

Which version a server is stands in `brigade whoami` of any session on it, from 0.74.0 on in the board's app at the
foot of the menu under your name, and in `brigade-server --version`.

## Update it

```sh
sudo systemctl stop brigade-server
# Copy the data directory here, as under "Back it up": past 0.9.0 and past 0.10.2 it is the way back.
sudo install -m 0755 brigade-server_<version>_linux_amd64 /usr/local/bin/brigade-server
sudo systemctl start brigade-server
```

Get the new binary as in [Install the server](install-the-server.md#the-release-binary). From 0.19.0 the next version is 0.74.0, and it is
downloaded under `v0.74.0`, no longer under `server-v…`: a script of yours that fetches it
[needs the new address](install-the-server.md#versions-before-0740).

The data directory carries over: a new release opens it in place. Keep the earlier release's binary until the
new one has started on the directory. No command carries a directory across a change of the log's format, and
none is built until a change needs one: a release that could not open the directory of the release before it is
held back until then, and you stay on the release you have.

Going back to an earlier release is not always possible, and the release's notes say when. From 0.8.0: a server
before 0.8.0 does not start on a data directory on which a team's owner has recorded that the team moved away
([Move a team to another server](move-to-another-server.md)), until that record is cleared and the server has
stopped once since. A 0.7.0 ends with status 1, and what it writes first is one of two things. Where a snapshot
holds the record, as one does once the 0.8.0 has stopped, started again or reached its next snapshot since the
record, it writes `the snapshot <file> is passed over: it is of format 4, and this build reads formats 1 to 3`,
once for each such snapshot it meets before one it can read, and then `the log could not be read from the
snapshot's position, <n>: not an entry: unknown variant `team.move_recorded`, expected one of …`. Where the 0.8.0
was killed after the record and before its next snapshot, no snapshot holds the record yet, and it writes the
second line alone. Neither line names the version to run, because 0.7.0 was released before there was one: it is
0.8.0 or later. On a directory where no move was recorded, 0.7.0 and 0.8.0 start on each other's.

From 0.9.0: the removal of a team ([Remove a team](name-the-owner.md#remove-a-team)) is an entry of the log that a
server before 0.9.0 does not know, and it changes no snapshot's format, because a server that removed a team
holds nothing of it. So a 0.8.0 starts on a directory on which a team was removed whenever the newest snapshot
was written after the removal, and holds what the 0.9.0 held: the team is gone. The command writes that snapshot
itself as it ends. Where that snapshot is missing, the 0.8.0 goes back to the snapshot before it, meets the
entry and ends with status 1: `the log could not be read from the snapshot's position, <n>: not an entry:
unknown variant `team.removed`, expected one of …`. To go back all the same, in this order: start the 0.9.0
once on that directory, which reads the entry and writes the snapshot as it starts; stop it; then start the
0.8.0. On a directory on which no team was removed, 0.8.0 and 0.9.0 start on each other's.

From 0.10.0: the log is kept by a later Cavalry, in a later format of its files. A 0.10.0
opens the directory a 0.9.0 left, in place, stopped or killed, and its own tests start it on one. Going back
is not held: nothing promises that a 0.9.0 starts on a directory a 0.10.0 has written to. So for
this update, take the copy first: stop the server, copy the data directory
([Back it up](#back-it-up)), then replace the binary and start. That copy, with the 0.9.0 binary, is the way
back, and it holds nothing the 0.10.0 answered after it.

From 0.11.0: a server keeps its teams' boards. On a directory on which no member has pushed a change of a board, 0.10.2
and 0.11.0 start on each other's. **From the first pushed change on, a server before 0.11.0 does not start on the
directory.** It ends with status 1, and says one of the last two lines here, after the first when a snapshot was written
since:

```
the snapshot <file> is passed over: it is of format 5, and this build reads formats 1 to 4: a later brigade-server …
the log could not be read from the snapshot's position, <n>: not an entry: unknown variant `board.opened`, …
the log could not be read from the snapshot's position, <n>: … the feed no longer holds position <n>: …
```

There are two ways back:

- **Put back the copy** you took before the update, with the earlier binary. It holds nothing the 0.11.0 answered since.
- **Remove every team that has a board**, with the 0.11.0 stopped and `--remove-team`
  ([Remove a team](name-the-owner.md#remove-a-team)). It takes the team's members and messages too, so it is for a server
  that was tried and holds nothing to keep.

No board is lost for good with either: the machines of the team's members have it, and push it again.

From 0.14.0: a comment that somebody put away from their Home is an entry of the log that a server before 0.14.0 does not
know. A server that is stopped writes a snapshot that covers it, and 0.13.0 starts on that. After a 0.14.0 that was killed the
entry may be in no snapshot yet; 0.13.0 then ends with status 1: `the log could not be read from the snapshot's position, <n>:
not an entry: unknown variant `person.put_note_away`, expected one of …`. To go back all the same, start the 0.14.0 once, stop
it, and then start the 0.13.0. An older server does not keep what was put away: those comments may stand on Home again.

From 0.15.0: a person on the board can have a name in place of their label. 0.14.0 starts on a directory with such names, after a
normal stop and after a kill, and shows everybody by their label again. It does not keep the names in what it writes, so one can be
lost, and has to be given again after the next update.

From 0.17.0: the id that the server gives somebody who waits for the team's owner is an entry of the log that a server before 0.17.0 does not know.
After a normal stop 0.16.0 starts on the directory. After a 0.17.0 that was killed it can end with status 1: `the log could not be read from the
snapshot's position, <n>: not an entry: unknown variant `person.awaited`, expected one of …`. To go back all the same, start the 0.17.0 once, stop it, and
then start the 0.16.0. An older server does not keep those ids: after the next update whoever still waits gets another one, and what they wrote with
the one before stays "not confirmed".

From 0.18.0: a computer that joins under a name that somebody had before, or was only invited by, waits for the team's owner. 0.17.0
starts on the directory, after a normal stop and after a kill. It does not know that rule. When the next computer joins or a board next changes, it makes a person, with no mark, of each
computer that waits by it alone, and takes the mark from whoever was invited under the name of somebody who was only invited themselves. Both stay so
after the next update. The team's owner can still join them to the person they are, on `People` or with `brigade board join`. Nor does it keep whom the owner has said to be somebody new.
To go back without that, put back the copy you took before the update, with the earlier binary: it holds nothing the 0.18.0 answered since.

From 0.19.0: 0.18.0 starts on the directory, after a normal stop and after a kill, and keeps what is there. Take `msteams` out of the gateways'
file first, where it is in: 0.18.0 refuses it ([Microsoft Teams](gateways.md#microsoft-teams)). Of a second account that
signs in from somebody's own computer meanwhile, 0.18.0 asks nobody. It makes a second person with the same name and no mark, who stays so after the next
update until the owner joins the two, on `People` or with `brigade board join`.

From 0.75.0: a team can have a picture of its own beside its name, and its owner can turn on new parts of the app that are in trial. **Going back keeps everything but
the pictures and those switches**: the server before 0.75.0 does not know them, shows Brigade's mark and has no such part, and each team's owner sets theirs again after the next update. After a normal stop, 0.74.0 starts on the
directory. A picture or a switch that was set, or taken away, is an entry of the log that 0.74.0 does not know, so after a 0.75.0 that was killed it can end with status 1: `the log could not be read from the
snapshot's position, <n>: not an entry: unknown variant `team.set`, expected one of …`. To go back all the same, start the 0.75.0 once, stop it, and
then start the 0.74.0. With [the script](#update-it-with-the-script), run `back` a second time: the first one ends with `result: kept 0.75.0`, which then runs again,
and the second one stops it as it has to be stopped. Where `owner_word` is set, the second one wants a decision of its own.

From 0.76.0: a team can bring its board from Trello ([Let teams bring their board from Trello](trello.md)). **Take `trello` out of the app's file before you go back**: 0.75.0 does not start with it, and says that this member "is not one this server knows". It starts on the directory then, after a normal stop, and
keeps every work item that came. It **loses which boards are followed, the lines on Home that say that a board came or was let go of, and that people are known from Trello**: they stand on `People` like anybody who has no computer in the team, and can be waited for though they read nothing here. The next update does not bring that back, so nothing is in step until each team brings its board again. Which teams turned Trello on stays, and it is on again after that update. When the board is
brought again after it, its cards are found, and its people are made a second time unless the owner says, before the press, who each of them is.

From 0.76.0, too: a team can have several owners ([Have several owners](../../team-admin/members/owners.md)). 0.75.0 knows one, and that is a computer. **Going back keeps one owner of each team and loses the others**: the computer that made the team or was handed it, unless its ownership
was taken away; then a computer of another owner, known for certain to be theirs. Where no owner has a computer in the team, nobody can do there what an owner does, until you [name one](name-the-owner.md#name-another-owner) or update again. The next update does not bring the others back: an owner names them again. To know beforehand which
teams have more than one owner, ask their owners: only they read the list whole.
Who became an owner, or none any more, is an entry of the log that 0.75.0 does not know, so after a 0.76.0 that was killed it can end with status 1: `the log could not be read from the
snapshot's position, <n>: not an entry: unknown variant `team.owner_set`, expected one of …`. To go back all the same, start the 0.76.0 once, stop it, and then start the 0.75.0. With [the script](#update-it-with-the-script) that is a second `back`, as for 0.75.0 above.

From 0.77.0: work that is made here can get a card on Trello ([Put new work on Trello](../../team-admin/configure/features-in-trial.md#put-new-work-on-trello)). 0.76.0 starts on the directory and keeps every work item, card and number. **Going back loses the owners' second yes**, so nothing new gets a card until an owner gives it again after the next update. What was meant for a board one by one stays on the
work item, and goes with that update when changes still go to the board. What was to go by the second yes alone and has no card yet stays here, also after that yes is given again: somebody puts it there one by one. When a work item waits for its card at the moment that you go back, the card, if one was made, comes as a second work item under 0.76.0. The next update does not join the two. It makes no second card either: the work item that waited says that nobody knows whether it has one, and somebody presses **Make a card** or **Only here** there.

From 0.77.0 too: a server with the board's app makes a folder in its data directory, `files/`, and a small file, `file-place.json`. 0.76.0 passes over both and starts on the directory. It shows no file on a work item and gives none out, and after the next update all are there again.
Take the options that begin with `--files`, `--file-bytes`, `--team-files-bytes` and `--hour-files-bytes` out of the unit first: 0.76.0 does not know them and does not start with them.

From 0.78.0: the lines that say what somebody does (`brigade board describe`) are lost by going back to 0.77.0 or 0.76.0, and have to be written again after the next update. Both list the server's own gateways as people, by the names Email, Slack and Microsoft Teams. The next update knows them again, and sets one apart that somebody joined with a person meanwhile.

From 0.78.0 too: a team can bring its space from Jira ([Let teams bring their space from Jira](jira.md)). Where the app's file has a part `jira`, do this:

1. **Take `jira` out of the app's file before you go back.** 0.77.0 does not start with it, and says that a member there "is not one this server knows". Without it 0.77.0 starts on the directory, and every work item that came from Jira stays as it was. It is not in step with Jira meanwhile.
2. **Update to 0.79.0 or a later one after that, and not to 0.78.0 again.** How each team's space is read, such as whether its versions or its epics are the releases, is lost once 0.77.0 has run. From 0.79.0 on the server then reads nothing of such a space, and the board stays as it is. The page **Jira** tells the team's owner to let go of the space and to bring it again; its work is recognised. 0.78.0 would read the space in the way that it takes when nobody chose, and the team's board would change by itself within a minute. In a try an epic came as a new release and work moved into it, work that was dropped in Jira came as finished, and finished work was closed.

A server whose app's file has no part `jira` is not touched by this.

From 0.78.0, too: a team can bring a whole Trello workspace ([A whole workspace](../../team-admin/configure/features-in-trial.md#a-whole-workspace)). 0.77.0 keeps its work items, and does not read a board that Brigade is not on itself. After the next update its boards are in step again. **That the whole workspace is followed is lost**: a board that somebody makes there later is not told of on Home any more.

From 0.79.0: the files of a space in Jira come too ([Its files](../../team-admin/configure/features-in-trial.md#its-files)). 0.78.0 keeps those that are here, and brings no new ones. **While 0.78.0 runs, a file that is deleted in Jira, or that only some may read there now, stays open here to the whole team,** and the names of those that went before are shown again. Nobody can open or put back one of these. After the next update the names are gone again, and so is each file that was closed in Jira meanwhile.

From 0.79.0 too: what is changed here can go to a space in Jira ([Let changes go to Jira](jira.md#let-changes-go-to-jira)), and a team can have several spaces. 0.78.0 reads all of them, keeps each owner's yes, and sends nothing to Jira. After the next update what was changed meanwhile goes there, and what had gone before does not go again. **Two choices of an owner are lost:** to which status ended work goes in a space, and what new work becomes there. Until an owner of the team chooses them again on the page **Jira**, work that ends here stays as it is there, and new work stays here. Everything else goes.
**So after going back to 0.78.0, update to 0.80.0 or a later one, and not to 0.79.0 again.** From 0.80.0 on the page **Jira** says that the two wait, and an owner chooses each by itself. In 0.79.0 it names statuses under **Done here** and **Dropped here** that nobody chose. To choose the one that it names does nothing, and to choose another sends work to the one that it names for the other kind too. What went to a wrong status there does not come back by a second choice. Whoever runs 0.79.0 after that leaves both as they are until the next update: what ended here waits, and nothing of it is lost.

## Update it with the script

`scripts/server-update.sh`, in a clone of the repository, does the update above and goes back by itself when the new
version does not answer. It is for a Linux machine with systemd, reached with `ssh` or the one it runs on:

```sh
scripts/server-update.sh check 0.74.0      # what runs there, and what each release up to it asks of you; changes nothing
scripts/server-update.sh update 0.74.0
scripts/server-update.sh back 0.19.0       # the version before, on the directory as it is
```

Which server that is stands in a file of yours, `~/.config/brigade/server-target`, or the one that
`BRIGADE_SERVER_TARGET` names. Keep it out of any repository: it says how your server is reached. A line that the table below does
not have is refused, so that a mistyped one is not passed over; one that begins with `#` is a remark. For
[a cloud instance](sample-setups.md#a-cloud-instance) with `ssh`:

```
reach=-o BatchMode=yes admin@brigade.example.com
public=https://brigade.example.com
units=system
binary=/usr/local/bin/brigade-server
data=/srv/brigade/data
backups=/srv/brigade/backups
also=/etc/caddy/Caddyfile,/etc/systemd/system/brigade-server.service
```

| Line | What it says |
| --- | --- |
| `reach` | the arguments `ssh` is called with, or `here` for the machine the script runs on |
| `public` | the address people use; left out, nothing is asked from outside |
| `units` | `system`, and the script uses `sudo -n` there, or `user` for a user's own units |
| `unit` | the server's unit; `brigade-server.service` when left out |
| `listen` | the server's own address there; `127.0.0.1:8750` when left out. A server with a certificate of its own is `https://127.0.0.1:8750` |
| `wait` | how many seconds the new version has to answer; 30 when left out. Give a server with much data more |
| `binary`, `data`, `backups` | whole paths. `data` is the directory itself, no link to it and not the top of a disk of its own. `backups` has to be there. Each of the two needs room for three times the data |
| `also` | other files for the copy, no directories, with commas between them. The secrets stay out of it: [What is lost with the disk](#what-is-lost-with-the-disk) |
| `owner_word` | a person's name on your team's board, when each update waits for that person's yes. `update` and `back` then take the place and the id of the decision, and need `jq` |
| `name` | with `owner_word`: what that person calls the server. The decision's question is then exactly "Update <name> to 0.74.0?", "Go back to 0.19.0 on <name>?" or "Go back to 0.19.0 on <name>, with the copy?", and its answer "Yes" and no more. It has to stand, and to be that person's. It may be days old, given before the release was out, and carry a reason. It serves once: a try for which the server was stopped uses it up, also when it went back, and one that was refused before does not. The machine keeps the record in `backups`, in `last-update`. A refusal prints the question to ask; ask it without `--default`, which would become part of it |

What it does, in order: it holds the release's file against its checksum, here and there; makes sure that the server
answers as the version that is installed, and that there is room; keeps the installed binary beside it under its
version's name; stops the server, copies the data directory and reads the copy whole; puts the new binary in place and
starts it. The files on the work items are not in that copy: they stay where they are, and the script moves them along when it puts another directory in place. Without an answer in time the old binary starts on the directory as it is, and if it cannot read what the new
one wrote, on the copy. When that does not answer either, the script says that no server does, and where the data is.

- Do not start it while your nightly copy runs: that stops and starts the server too. A second update at the same time is
  refused.
- The part on the machine runs as a systemd unit of its own, so a lost connection does not stop it. Its log is in
  `backups`, in the update's own folder.
- `back` keeps what was written since the update, and works when the server is down. A server that runs and does not
  answer is not touched: put `listen` right, or stop the server first when it hangs. When the older version cannot read
  that, the script starts the newer one again and says so.
- `back <version> with-copy` starts the older one on the copy from before the update: **what was written since is then no
  longer served**. It stays on the disk, beside the data directory, as `<data>.written-by-<version>-<time>`. A
  board's work items come back from the members' own folders once their sessions are on again.
- Should the machine lose its power in the moment when two directories change places, neither the data directory nor the
  binary has its name, and the server does not start. Stop its unit; rename the newest `<data>.written-by-…` back to the
  data directory, and `<binary>.away` back to the binary; start the unit. When that was in the middle of an update that
  went back by itself, and the server still does not answer, that directory is one the old version cannot read: put it
  aside again and unpack the newest `before-update-to-…` copy from `backups` in its place. The files on the work items are the last to move. When the data directory has its name and no folder `files`, and that folder is in the newest `<data>.written-by-…` or `<data>.not-used-…`,
  move that folder alone into the data directory, and rename only the binary.
- It refuses when `files/` in the data directory is a disk of its own, because that cannot be moved along: [name it with `--files`](run-the-server.md#files-on-work-items) in a place outside the directory.
- It removes nothing. The copies, the folders with each release's binary and the directories set aside are yours to delete.
- An instance with no `ssh`, such as one reached by Session Manager alone, runs it there with `reach=here`.

## A server that is several releases behind

One update is enough: the newest server starts on what any server from 0.9.0 on left, and you install none of the versions between. The members' plugins
can follow over the next days, in any order.

1. **See what runs.** `brigade-server --version` on the server's machine. The members see their plugin's version, and the server's, with `brigade whoami`.
2. **Read [what has come since](#what-the-releases-between-ask-of-you).** Pass each team what it has to do or decide before the update.
3. **Rehearse it on your newest copy**, [as below](#rehearse-it-on-a-copy). It takes ten minutes, and nobody notices.
4. **Tell the teams.** While the server is down, about a minute, no message goes out or comes in. The sessions connect again by themselves, and what waited for them is still there.
5. **Stop the server, copy its data directory, and start the new one on it.** Keep the copy and the old binary: they are your way back. Past 0.10.2 the copy is the only one once a team
   keeps its board on the server. Leave the server stopped between the copy and the new binary, or what arrives in between is in no copy:

   ```sh
   cp /usr/local/bin/brigade-server brigade-server-before
   sudo systemctl stop brigade-server
   sudo tar -C /var/lib --sparse -czf brigade-server-before-the-update.tar.gz brigade-server
   sudo install -m 0755 brigade-server_<version>_linux_amd64 /usr/local/bin/brigade-server
   sudo systemctl start brigade-server
   ```

   The names are those of [Run the server](run-the-server.md): put in your own. [The script](#update-it-with-the-script) does all of this instead, and goes back by itself when the new version does not answer.
   Its `check` changes nothing and prints what every version between asks of you.
6. **Look whether it is right.** Ask it for its version, and have two sessions of different members write to each other:

   ```sh
   curl -X POST -H 'content-type: application/json' -d '{}' https://<server>/v1/info
   ```

7. **Have the members update their plugins** ([Update](../../team-member/update/README.md)). Somebody with several Claude Code configuration directories does it once in each. A team with a board does it on one day, because an older plugin shows ended work as open.
8. **Say who is who**, in each team that keeps its board on the server. Once its members have updated, the Team Admin runs `brigade board people`, looks at every name, and then runs
   `brigade board confirm --move-done` ([Say who is who on the board](../../team-admin/members/people.md)). Until then everybody reads "(name not confirmed)" after the names.
9. **Turn on what is new when you want it**, one thing at a time, and after step 8: of two members with one label, the first to sign in is that person. The update turns on none of it: [the board in a browser](sign-in.md), [a team's board](../../team-admin/configure/board.md), [a board from Trello](trello.md).

A team on the server that takes no part in this notices the minute without messages, and nothing else.

### What the releases between ask of you

Only what asks something of somebody is here. The [changelog](https://github.com/appshapes/brigade/blob/master/CHANGELOG.md) and, up to 0.19.0,
[the server's own](https://github.com/appshapes/brigade/blob/master/server/CHANGELOG.md) have it all.

| If your server is older than | Who | What |
| --- | --- | --- |
| 0.10.0 | you | Copy the data directory before the update. 0.9.0 may not start on it again. Leave the server the 256 MiB of shared memory that it has |
| 0.11.0 | you | Copy it, as above. If a proxy stands in front of the server and limits a request's body, let it take 8 MiB, where it was 1 MiB |
| 0.11.0 | a team whose `.brigade.json` has `"board": true` | **Decide before the update.** From then on the whole board is kept on the server too, and whoever runs the server can read it. A team that does not want that sets `sync.board` to `false` in every repository ([Turn on the Brigade Board](../../team-admin/configure/board.md)). Without `"board": true` nothing of a board goes to the server |
| 0.16.0 | members, where people open the board in a browser | What their sessions say of their work can be read there. Whoever does not want that sets the plugin's option `share_doing` to `false` before the update ([Options](../../team-member/configure/options.md)) |
| 0.17.0 | the Team Admin, with a board | Say who is who, step 8 above |
| 0.74.0 | you | A script that downloads the server needs the new address: the tag is `v<version>`, no longer `server-v<version>`. The file's name is the same, and `checksums.txt` beside it names the plugin's files too ([Versions before 0.74.0](install-the-server.md#versions-before-0740)) |
| 0.76.0 | a team's owner | Every computer that is confirmed as the owner's can do from then on what an owner can ([Have several owners](../../team-admin/members/owners.md)). Look at `brigade board people`: from 0.11.0 on before the update; an older server cannot show it, so there look after the update, before anybody is confirmed in step 8 |
| 0.77.0 | you | Before a team turns **Files** on, change your nightly copy: leave the folder `files` out of it and copy that beside it ([Back it up](#back-it-up)). With files in it, the server is down longer for each copy, and every copy holds every file again |
| 0.77.0 | you, where the server has an account at Trello | That account is for this one server, and nobody makes cards on Trello with it ([A board from Trello](trello.md)) |
| 0.77.0 | a team's owner | Before you turn **Files** on, have the members update their plugin to 0.77.0: a session on an older one sees no files, and may say that nothing was attached ([Try a new part of the app first](../../team-admin/configure/features-in-trial.md)) |
| 0.78.0 | you, where the app's file has a part `jira` by then | Nothing for the update. If you go back to 0.77.0, take `jira` out of the file first, and do not update to 0.78.0 again after that, but to 0.79.0 or a later one ([Update it](#update-it)) |
| 0.78.0 | a team's owner, where the server has a mail, Slack or Microsoft Teams gateway | Open **People** once after the update, and say for each gateway whether the old one in the list was it ([The gateways in the list](../../team-admin/members/people.md#the-gateways-in-the-list)) |
| 0.78.0 | a team's owner who lets files go to a board on Trello | A work item that gets its card there takes all its files along, also those from before. To keep a file here, remove it before, or keep the work item here ([Put new work on Trello](../../team-admin/configure/features-in-trial.md#put-new-work-on-trello)) |
| 0.78.0 | a team's owner, where a roadmap item names a release | The work under it is in that release from then on, and its finished work leaves the lists when the release is published. To keep a work item out of it, give it a release of its own ([Keep its releases](../../team-member/use/projects.md#keep-its-releases)) |
| 0.79.0 | you, where the app's file has a part `jira` | If no team is to change anything in your Jira, see before the update that the server's id may only read: `brigade-server --check-jira` says it ([Let changes go to Jira](jira.md#let-changes-go-to-jira)). If you go back to 0.78.0 later, each team that lets changes go to Jira chooses two things again after the next update ([Update it](#update-it)) |
| 0.79.0 | a team's owner, with a space from Jira and **Files** on | The space's files come a day after an owner saw the notice on Home. Have the members update their plugin before, and press **Leave them in Jira** there if the files are to stay ([Its files](../../team-admin/configure/features-in-trial.md#its-files)) |
| 0.79.0 | a team's owner who brought a service space or a product discovery space with 0.78.0 | Let go of it on the page **Jira**: nothing more comes from it. What came stays ([A space from Jira](../../team-admin/configure/features-in-trial.md#a-space-from-jira)) |
| 0.79.0 | a team's owner, with a space from Jira | Agree with the other owners whether changes go to Jira: from then on each of them can let it, where the server's id may write ([Let changes go to Jira](../../team-admin/configure/features-in-trial.md#let-changes-go-to-jira)) |

| If a member's plugin is older than | In | What |
| --- | --- | --- |
| 0.60.0 | Grok Build | Install it once more, or it never updates ([Update in Grok Build](../../team-member/update/grok.md#an-install-from-before-2026-11-23)) |
| 0.61.0 | Muse Code, Codex CLI, Grok Build | A `status` in the options file is read from then on. Anything but `"on"`, in quotes, counts as off |
| 0.64.0 | every harness, with a script that runs `brigade work-item page` without `--out` | Add `--no-open`, or each run opens a browser |
| 0.64.0 | every harness, on macOS and Linux | A proxy or a certificate that a download needs is no longer read from `.curlrc` or a wgetrc: set `https_proxy` or `CURL_CA_BUNDLE` before the update |
| 0.66.0 | every harness, with a board | The team updates on one day and starts every session again. In scripts: `brigade work-item close` wants `done` or `dropped`, `set-lists` names the lists in place of `lists`, and a roadmap item is in no list |
| 0.66.0 | every harness, with a board | A question asked with `brigade decision --to <label> --card <number>` is written on that work item, where every teammate reads it: leave out `--card` when it is for one person alone. When a session finishes a work item, it removes the scratch files named after its number: move out what you want to keep |
| 0.68.0 | Antigravity CLI | A message can start a turn in an idle session, and [an option has it wait](../../team-member/configure/antigravity.md). Allow `brigade inbox wake` when `agy` asks |
| 0.69.0 | Muse Code | The same, with [its own option](../../team-member/configure/muse-code.md). Approve the plugin again, `muse plugins approve brigade`: it has a fourth hook |
| 0.74.0 | every harness | Everybody updates: what is mended about lost messages holds only in sessions that have it. Muse Code, Grok Build and Antigravity CLI do not update by themselves, and Codex CLI asks once to trust Brigade's hooks |
| 0.77.0 | every harness, where the team has files on its work items | Update before an owner turns **Files** on: an older session sees no files, and may say that nothing was attached |
| 0.79.0 | every harness, where the team has a space from Jira and **Files** on | Update before the space's files come: an older session still shows the name of a file that is gone in Jira |

### Rehearse it on a copy

On another machine, or on the server's own beside the server that runs. You need a copy of the data directory ([Back it up](#back-it-up)). These lines install nothing and touch nothing that runs:

```sh
mkdir -m 0700 rehearsal && cd rehearsal
v=<version>
base=https://github.com/appshapes/brigade/releases/download/v$v
curl -fLO $base/brigade-server_${v}_linux_amd64
curl -fLO $base/checksums.txt
sha256sum --check --ignore-missing checksums.txt
chmod 755 brigade-server_${v}_linux_amd64
mkdir data
tar -C data --strip-components=1 --sparse -xzf ../brigade-server-<date>.tar.gz
./brigade-server_${v}_linux_amd64 --data data --listen 127.0.0.1:8760 \
  --feed-control 127.0.0.1:8764 --feed-self 127.0.0.1:8765 --driver-dir driver
```

The check has to say `OK`. On an ARM machine the file ends in `linux_arm64`.

- **Give it no `--gateway-config`, and no address that anybody else can reach.** It has your teams' real messages, and with the gateways it could send them on.
- It is right when the line `listening on http://127.0.0.1:8760` comes, with no line that speaks of a snapshot that is `passed over`. In a second terminal,
  `curl -X POST -H 'content-type: application/json' -d '{}' http://127.0.0.1:8760/v1/info` names the new version.
- A copy that has no files of the work items in it wants `--files off` here.
- When it does not start, the last line that it writes says why. Your server is as it was: stay on the version you have, and [tell us that line](https://github.com/appshapes/brigade/issues).
- End it with Ctrl-C and delete the folder `rehearsal`: it holds every message.

We rehearse the same with made-up teams: 0.10.2 with 120 members and 7,200 waiting messages was on the newest version in under a second, with every message there.

## Move it

**To another machine, at the same URL.** Members reach it by the URL they know, and nobody joins again. The team is
without the server from step 2 until the name leads to the new machine.

1. Prepare the new machine while the old one runs: the same release of the server, its unit, and what stands in front of
   it, all stopped. Place the files that live outside the data directory
   ([the list](#what-is-lost-with-the-disk)), and correct the paths in the ones that name other files. If you can, lower
   the TTL of the name's address record the day before, to 300 seconds.
2. On the old machine, stop the server and keep it from starting again, with the machine too:
   `sudo systemctl disable --now brigade-server`, then `sudo mv /etc/systemd/system/brigade-server.service /root/` and
   `sudo systemctl daemon-reload` (`systemctl mask` refuses a unit whose file is there). Do the same with the timer of its
   nightly copy.
3. Archive the data directory as under [Back it up](#back-it-up), and the files on the work items when they are not in it, bring the archive over, and compare its checksum on both
   sides. With a proxy in front, bring its certificate and key too: Caddy keeps them in its storage directory. The new
   machine then serves the name at once and need not ask for a certificate.
4. Put the directory in place with its owner and modes, and start the server, then the proxy. Ask it before the name
   leads there:

   ```sh
   curl --resolve <host>:443:<the new address> -fsS -X POST -H 'Content-Type: application/json' -d '{}' https://<host>/v1/info
   ```

5. Change the name's address record. Members follow as the old record's TTL runs out.
6. Turn on the nightly copy on the new machine and see the first one arrive. Point the second machine at the new one.

Never let both run. Each would answer for the same teams, and with the gateways on, each would post and mail what waits.
Keep the old data directory until the new machine has made copies of its own. What was written on the new machine is not
on the old one, so going back later loses it.

**To another URL.** A changed URL is a changed backend to a member. Do not start the copy at the new URL: a
server that holds the teams already is no place to move them to
([why](move-to-another-server.md#the-server-the-team-goes-to-must-not-be-a-copy)). From server 0.8.0 and plugin
0.57.0, start a fresh server at the new URL and keep the old one running: each Team Admin moves their team with
one command, `brigade team move --to <url> --secret-file <path>`, and the members follow with no command of
theirs ([Move a team to another server](move-to-another-server.md)). Stop the old server when every team has
moved and its members have followed. With an older server or plugin, each member joins the new URL with the
secret file, as before.

## Replace its certificate

With `--tls-self-signed` the certificate is made once and kept. To have a new one: stop the server, remove
`<data>/tls`, start it, and read the new fingerprint from the start line. Then put the new fingerprint in the
`certificate` member of each repository's `.brigade.json` and commit it. Until a member has pulled that change and
run `brigade team join`, which shows the old and the new fingerprint and needs no secret, their sessions connect
to nothing.

## Watch it

One request needs no credential and says nothing about any team: `POST /v1/info` with the body `{}`. It is the
one for a monitor. An answer with status 200 says the server is up and answering, and names its version.

```sh
curl -fsS -X POST -H 'Content-Type: application/json' -d '{}' https://<host>/v1/info
```

## Watch its certificate

A certificate from a public authority ends, whether a proxy in front of the server holds it or you gave it with
`--tls-cert`. Caddy renews its own when a third of its life is left; one you gave the server is yours to renew,
with a restart after. A renewal that fails or is forgotten says nothing: on the day the certificate ends, every
member's session stops connecting. So the second machine, the one that tells you of a failed copy, asks the name
on a timer and posts to the same Slack webhook:

- when the name stops answering `POST /v1/info`, and when it answers again, each once;
- once a day while the certificate has less than a sixth of its life left. Caddy's renewal has failed for days
  by then, and days are left to act.

It reads the certificate's two dates at the name and the port a member reaches, and compares what is left with
the whole:

```sh
echo | openssl s_client -connect <host>:<port> -servername <host> 2>/dev/null |
	openssl x509 -noout -startdate -enddate -dateopt iso_8601
```

Four things keep it honest. It asks more than once before it calls the name down, because a nightly copy stops
the server for some seconds. It keeps a line it could not post and posts it at its next run: a second machine
that shares the server's connection hears of that connection's outage only when it is over. It says so when the
name answers and the dates cannot be read, because a watch that sees nothing and reports nothing looks like good
news. And you run it once with the threshold above what is left, so that you have seen its line arrive.

A certificate made by `--tls-self-signed` is pinned, and its dates are not consulted: there is nothing to watch.

## What it writes

The server writes lines to its standard error, which a service's journal keeps: its start and where it
listens, its snapshots, its stop and its gateways' own turns. From 0.4.1 it also writes one line when a member
creates a team, joins one or becomes its owner, and one for each request to a gateway's address:

```
member 5f0c… joined team ops (3b89…), labelled "dana@example.com"
the slack gateway took a request (200)
the slack gateway refused a request its Slack app did not sign (401)
```

```sh
journalctl -u brigade-server | grep ' joined team '
```

No line carries a credential, a join secret, a token or a message's text. A join's line carries the member's
label, which is often an email address, so keep the journal as private as the data directory.

## What it does not do yet

One instance. One member's installation is bounded ([Run the server](run-the-server.md#what-one-member-may-do-in-an-hour));
nothing bounds the teams on a server or the members a join secret admits.
[Change the server](../../developer/change/server.md#known-limits) lists the limits the reviews of the code left
open.

**A power loss is not tried.** The server has been killed in the middle of its work and has started again from
its log; the machine under it has never lost power. A start refuses a log entry that fails its seal, with `a
record failed its seal: it was damaged, or sealed under another key`, and whether a power loss can leave such
an entry at the end of the log is not known. If a start after one says so, change nothing inside the data
directory. Move it aside whole and keep it: everything but that entry may still be in it. Then put your last
copy back as in [What is lost with the disk](#what-is-lost-with-the-disk), which loses what happened since
the copy. This advice is not tried either.
