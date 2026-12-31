# Run the server

```sh
brigade-server --data /var/lib/brigade-server --listen 0.0.0.0:8743 --tls-self-signed
```

`brigade-server --help` lists every option. A start that cannot go on says why in one line and changes nothing.

## The data directory

`--data` is the one thing the server needs. It creates the directory, mode 0700, and keeps everything in it:

| In it | What |
| --- | --- |
| `feed/` | the ordered log of every change, the record of truth |
| `snapshots/` | the state at a point of the log, so that a start reads little; the newest three are kept |
| `record.key` | the key the log's entries are sealed under; a directory that has a log and has lost this file is refused |
| `tls/` | the certificate the server made for itself and its key, with `--tls-self-signed` |
| `gateway/` | the gateways' own records, with `--gateway-config`: the credential each is a member by, which thread a carried message belongs to, and who added the app in Microsoft Teams |
| `files/` | from 0.77.0, with `--app-config`: the files on the work items, unless `--files` names another folder ([Files on work items](#files-on-work-items)) |
| `file-place.json` | which folder or bucket those files are in, and its mark |
| `file-state/` | with the files in [a bucket](#files-in-an-s3-bucket): what is on its way there, and up to 1 GB of the files that were asked for last. It can be lost |
| `lock` | one server per directory |

Run the server as a user of its own, and give that user the directory and nothing else.

**A server started on an empty or a missing directory is a new server.** It starts without complaint, at the same address,
and knows no team and no member. So once a team lives on it, have the unit refuse such a start, for a volume that is not
mounted or a copy that is not yet put back. In its `[Unit]` section, from the second start on:

```ini
AssertPathExists=/var/lib/brigade-server/record.key
```

## How it serves HTTPS

With no option the server serves plain HTTP on `127.0.0.1:8743` and nowhere else. To be reached from other
machines it serves HTTPS, one of three ways:

| Option | Use it when | The team file |
| --- | --- | --- |
| `--tls-self-signed` | you have no certificate and want none to manage | pins the fingerprint the server prints |
| `--tls-cert <file> --tls-key <file>` | you have a certificate for the server's name, from a public authority or your own | needs no fingerprint when members' machines already trust the certificate; pins it otherwise |
| `--tls-in-front` | a proxy or a tunnel in front of the server ends TLS | as the proxy's certificate requires |

- **`--tls-self-signed`.** On its first start the server makes a key and a certificate and keeps them in
  `<data>/tls`; every later start serves the same one. Its start line names the fingerprint, `(certificate
  sha256:…)`, and that is what the Team Admin passes to `team create`. Members' sessions then accept that
  certificate and no other: no authority, name or date is consulted, as with an SSH host key.
- **Your own certificate.** The server reads the two PEM files when it starts; after you renew the certificate,
  restart it. The start line names this certificate's fingerprint too.
- **A proxy in front.** The server then serves plain HTTP, and whatever stands in front can read everything. It
  must pass the `Authorization` and `Brigade-Create-Token` headers, allow a body of 8 MiB, hold a quiet request
  open for more than 30 seconds, and never send a `POST` again by itself.

A start that would put plain HTTP on an address that is not loopback, with none of the three, is refused.

## Who may create a team

Anyone who can reach the server can create a team on it. A team is still closed by its join secret: creating one
gives no way into another.

To require a token, put one line of your choosing in a file only the server's user can read, and start the server
with `--create-token-file <file>`. Creating a team then needs that token, and the Team Admin gives `team create`
the path of a file that holds it ([Hand over the values](hand-over-the-values.md)).

From server 0.7.0 the same rule says who may move a team here, from a Supabase project or from another server. The Team Admin's one
command, `brigade team move --to <url> --secret-file <path>`, has the running server take the team in: with no
token, for anyone who can reach the server and holds a team's join secret; with one, for a Team Admin who also
gives the command `--create-token-file <path>`
([Take in a team that exists](take-in-a-team.md#by-request-with-the-server-running)).

## What one member may do in an hour

From server 0.6.0 one member's installation, which the server knows by its credential, is held to the numbers a
team in a Supabase project meets. They are the server's own and there is no option for them.

| | |
| --- | --- |
| Teams created | 5 in an hour |
| Sessions opened | 120 in an hour, over all its teams; a session that comes back is not counted |
| Changes of boards | 64 MiB of new ones in an hour, over all its teams, from server 0.11.0; one work item's change is about 1 KB |
| Joins that failed | after 5 in fifteen minutes its next join is refused, the right secret included, until the oldest is fifteen minutes old; a join that succeeds clears them |

- A member who meets one is told `rate_limited`, which bound it was and how long to wait.
- The teams and the sessions are counted from the server's log, so a restart keeps the count. The failed joins
  and the boards' changes are counted in memory, and a restart forgets them.
- The server's own gateways are not held by the failed joins: one that was put out of its team still joins
  again within about a minute of its secret file being replaced ([Open the gateways](gateways.md)).
- **None of this holds a stranger.** A caller with no credential is a new member with each request, so a server
  that strangers can reach can still be filled by them. What holds them is a creation token (above), a server
  that is not on the public internet, or a limit by address in the proxy in front of it, which is the one place
  that sees the address.

## Files on work items

From 0.77.0 a server with the board's app can keep files on a team's work items. It keeps them on its own disk, and no
option is needed. Whoever may read a board may open its files, and whoever can read the folder can read them all.

| Option | What it says | Left out |
| --- | --- | --- |
| `--files <folder>` | another folder for them, on a larger disk for example, by its whole path. The server's user has to be able to write there | `files/` in the data directory |
| `--files s3://<bucket>/<prefix>` | [a bucket of S3](#files-in-an-s3-bucket), for a server on a machine at AWS | |
| `--files off` | the server keeps no files. What it had stays on the disk, and nobody can open it until the option is gone | |
| `--file-bytes <bytes>` | the largest file | 25 MB |
| `--team-files-bytes <bytes>` | what one team's files have together | 5 GB |
| `--hour-files-bytes <bytes>` | what one person adds in an hour, in at most 4,000 files; counted anew when the server starts | 250 MB |

- **The disk is never filled.** The server takes no file that would leave less than 2 GB free, or less than a tenth of a
  disk under 20 GB. The person is told that the server's disk has no room for it.
- **A removed file is closed at once and deleted after 30 days.** Until then it can be put back. An upload that nobody
  finished goes after two days. The days are counted while the server runs with its files on.
- **To put the files in another folder later**, stop the server, move the folder whole, and name its new place with
  `--files`. The server knows the folder by a mark in it, and once it has kept a file it does not start on another: with a
  disk that is not mounted it says so, instead of showing a board without its files. Each server has a folder of its own.
- **`--check-files` says whether a place works** before the server uses it: `brigade-server --check-files --files <place>`, as the
  server's user.
- **`--remove-team` deletes the team's files**, wherever they are. On a copy of the data directory it never touches the files
  of the server that the copy was made of: it deletes those that are in the copy, and refuses when the copy names a folder
  of that server's. After you put an older data directory back, start the server once before you remove a team. One copy it cannot tell
  from the server: with the files in a bucket, one that was made since the server's last start and runs under the same host name and path,
  as a second container does. Never remove a team on such a copy.

### Files in an S3 bucket

A server on a machine at AWS can keep them in a bucket. It goes in with the role of the machine, and there is no key to keep. The bucket needs no public access: everybody still gets a file from the server alone.

1. Make a bucket, or take one that you have, and choose a prefix that nothing else uses, such as `files`. The bucket's name has no dot in it.
2. Give the instance's role these rights:

   ```json
   {
     "Version": "2012-10-17",
     "Statement": [
       {
         "Effect": "Allow",
         "Action": ["s3:GetObject", "s3:PutObject", "s3:DeleteObject", "s3:DeleteObjectVersion"],
         "Resource": "arn:aws:s3:::<bucket>/<prefix>/*"
       },
       {
         "Effect": "Allow",
         "Action": "s3:ListBucket",
         "Resource": "arn:aws:s3:::<bucket>",
         "Condition": {"StringLike": {"s3:prefix": "<prefix>/*"}}
       }
     ]
   }
   ```

3. On the machine: `brigade-server --check-files --files s3://<bucket>/<prefix>`. It writes, lists, reads and deletes one small file, and names the right that is missing. Do this with the rights above and no others, and go on only when it says `files can be kept in`: a role with wider rights would hide what is wrong with them.
4. The server asks the machine for the role's pass at `169.254.169.254`. If its unit has the line `IPAddressDeny=169.254.169.254`, as [our sample](sample-setups.md#a-cloud-instance) has, take it out there: the check in step 3 runs outside the unit and does not see it. From then on the server can do whatever the role may, so give the role the rights above and nothing that the server does not need.
5. Add `--files s3://<bucket>/<prefix>` to the server's options and start it again. A server that has files already takes them along first ([below](#take-the-files-to-another-place)).

- **In a bucket that keeps versions**, the server deletes a removed file with its version. Without `s3:DeleteObjectVersion` the file is only hidden and its bytes stay, until a rule of the bucket ends them; the check says so.
- **The bucket is in no copy of the data directory.** A copy of it is yours to set up. Keep one of everything for longer than 30 days, or none of what is deleted, as you promised your team.
- **Each server has a prefix of its own.** Start a copy of a data directory with `--files off`: with the same bucket, it would count the days in the place of the server that it was made of, and after 30 of them delete files that the other one took since, though a work item has them.
- **In a container** the machine's address for the role is one step too far: set the instance's `http-put-response-hop-limit` to 2. Give the container a fixed `--hostname` as well: `--move-files` and `--remove-team` take the bucket's files for another server's when the name changes with each container. A copy of the server under that name has another one, or `--files off`.
- **When S3 does not answer**, no file can be opened or added, and the messages and the boards go on. The server also starts then, except the first time. It does the same when the machine's role lost its rights, and its log says so.
- S3 through a NAT gateway costs money for each GB; a gateway endpoint for S3 costs none, when the bucket is in the machine's region.
- A bucket with a KMS key of your own needs the rights on that key as well. We did not try that.

### Take the files to another place

From the folder to a bucket, back, or from one bucket to another, with the server stopped, as the server's user:

```sh
brigade-server --move-files --data /var/lib/brigade-server --files s3://<bucket>/<prefix>
```

It copies every file, compares each with what it was, and says how many there are. If it breaks off, run it again: it goes on. Then change `--files` in the server's options and start it. The old place keeps what it had: delete it once
the server runs, because a file that is removed from now on is deleted in the new place alone. The server does not start on the old place
any more; to go back there, move the files again. What was deleted meanwhile is deleted there too, in the first night, and
the move names each team that you removed meanwhile and that still has files there.

## As a service

A unit for systemd, `/etc/systemd/system/brigade-server.service`:

```ini
[Unit]
Description=Brigade server
After=network-online.target
Wants=network-online.target

[Service]
User=brigade
ExecStart=/usr/local/bin/brigade-server --data /var/lib/brigade-server --listen 0.0.0.0:8743 --tls-self-signed
Restart=on-failure
TimeoutStopSec=30

[Install]
WantedBy=multi-user.target
```

```sh
sudo useradd --system --home-dir /var/lib/brigade-server --shell /usr/sbin/nologin brigade
sudo install -d -o brigade -g brigade -m 0700 /var/lib/brigade-server
sudo systemctl enable --now brigade-server
journalctl -u brigade-server | grep 'listening on'
```

The server stops on `SIGTERM`: it takes no new connection, answers what it is answering, writes a snapshot and
ends. A stop that comes while it is still reading its log ends it at once, by the signal, before it has said
`listening on`; nothing is lost, since the log is what the next start reads. A start after a crash reads the log from the newest snapshot; nothing it had answered is lost.

## As a container

```sh
docker run -d --name brigade-server --restart unless-stopped --shm-size=256m \
  -p 8743:8743 -v brigade-server-data:/data \
  ghcr.io/appshapes/brigade-server:<version> --listen 0.0.0.0:8743 --tls-self-signed
docker logs brigade-server 2>&1 | grep 'listening on'
```

The image already names `--data /data`; what follows the image's name are the server's other options. Keep the
volume: it is the data directory.

## Memory and ports

- **Shared memory.** The log's driver keeps its pages in `/dev/shm`. The server needs 21 MiB there, and 201 MiB
  for as long as its data directory holds what 0.9.0 or an earlier release recorded, which a start reads back.
  It checks before it goes on; without the room, it ends with the number it found. A container gets 64 MiB
  unless you pass `--shm-size`; 256 MiB serves both. `--driver-dir <dir>` names another place.
- **Memory.** From server 0.11.0, a board that somebody has open in the app is kept in memory for an hour after the last
  request, at about five times the size of its changes: 17 MB for a board of 355 work items, 250 MB for one of 5,000 that is
  as busy. A server without `--app-config` keeps none.
- **Ports.** Members reach the TCP port of `--listen`. The log uses UDP ports 8744 and 8745 on loopback; they are
  the server's own and are not to be opened to anyone.
