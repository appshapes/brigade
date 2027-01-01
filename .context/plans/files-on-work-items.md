# Files on a work item

Status: **a plan, 2026-12-30**. Roadmap item 780, the owner's ask (decision `780 ebf94211`), in eight work items, 781 to 788. What is said of our own code was read on `master` at `0d24b9da`. What is said of Trello, Jira, S3 and browsers is
[the research for 780](../../docs/research/work-item-files.md), read and tried on 2026-12-30; section 13 has what was tried at Trello that day, and what is marked **(seen)** stands on it. The designer's drawing, with the words, is [files-on-work-items.png](files-on-work-items.png), and section 6 says what it settles.

**What the owner decided:** files on work items come before the sync with Jira; of a Trello board, the files of the open cards alone; where files are kept is the operator's to set, the server's own disk or an S3 bucket among the choices (`780 ebf94211`).
A removed file is closed to everybody at once and deleted after 30 days (`780 9b94d0a9`).

**What the advisor ruled:** a session may add a file without its user's word, within section 6's bounds (`780 d1a2af46`); lower limits; a text opens in place; a link to a card that is here reads as that work item.

## 1. The shape

1. **A work item has files.** A file has an id, a name, a size, a kind and a fingerprint (SHA-256). These five are a change of the board like any other, so they are on every member's machine. **The bytes are on the server's side
   alone.**
2. **The server passes all bytes itself**, in and out, with either kind of store. One rule says who may open a file: whoever may read the board. No bucket is public, and no address of a file works for somebody who is not signed in.
3. **The store is the list.** The server keeps a file under `<team>/<file id>`, never writes it again, and keeps no second record of it, in no log entry and no snapshot. What the kind is, it reads from the first bytes.
4. **Bytes that no work item names go 30 days later.** This one rule covers a removed file, an upload that nobody finished, and a server that was put back from an older copy (section 5).
5. **Small pieces.** A file travels up in pieces that fit the request size of today, so no operator has to change a proxy, and an upload that broke off goes on where it was.
6. **Trello, and later Jira, is one more way in** to the same store, with the same change on the work item.

A team that is not on a Brigade server has no files: there is nobody to keep the bytes. The command says so.

## 2. What the board holds

One new member of a change, `files`, beside `comment` and `set`:

```json
{ "files": [ { "id": "3f2a9c01d4e87b56", "name": "checkout-on-phone.png", "size": 184201, "kind": "image/png",
               "print": "sha256:…", "wide": 1170, "high": 2532, "small": true } ] }
{ "files": [ { "id": "3f2a9c01d4e87b56", "gone": true } ] }
{ "files": [ { "id": "3f2a9c01d4e87b56", "gone": false } ] }
```

- It is a list of at most 20, so that a comment and the pictures pasted into it are one change: both are there, or neither.
- The first adds, the second takes away, the third puts back. The latest of those two counts. A file's bytes never change, so the first change that adds it says what it is, and one that adds it again says nothing, also when it was taken away.
- `name` is cleaned as every text is, without a path and at most 200 characters. The server gives `id`, `size`, `kind`, `print` and the two sides of a picture; a change that says something else than the bytes are is anybody's
  forgery, and the server serves by what the bytes are.
- For a file from Trello, `theirs` says so as it does today, and `there` is the attachment's id. The file's id is made of the connection and of that one, so a second bring, or a step that broke off, makes no second copy.
- **A picture inside a text.** Ours is written `![checkout](file:3f2a9c01d4e87b56)`. Trello's stays as Trello wrote it. That is the address of a smaller version, `…/cards/<card>/attachments/<attachment>/previews/<version>/download/image.webp`
  **(seen)**, so the reader finds the file by the attachment's id in it. The text is not changed, so nothing of it goes back to Trello different. When the file is removed the text stays **(seen)**: in its place stands "checkout-on-phone.png was removed.",
  which the reader knows from the changes.
- **A small version of a picture.** One over 300 KB can have a second, small one of at most 200 KB beside it in the store, under the same id. The app's browser makes it as the picture is added, and Trello has some of its own. The server makes none. Where there is
  none, a grey field with name and size stands until somebody presses it.
- **A link at Trello is a link here**: a member `links` of `elsewhere`, at most 50, each with a name and an address, shown with the card's other facts. One whose address has the short code of a card that is here reads as that work item, with
  its number and title. On the first real board that we counted, most links are such. We add no links of our own: they belong in the description.
- Roadmap items have files too, being work items. Requirements, projects and decisions have none.
- A line of the history names the first five files of a change, each name up to 60 characters, and counts the rest.
- At most 100 files on a work item (a work item holds 2,000 changes). That is the writer's to hold; a reader takes 1,000, the removed ones among them.

**An older reader** passes over a member that it does not know: a plugin from before shows no file and no line of history for it, and everything else as before. A picture in a text reads there as its Markdown.
The rules go into `internal/harness/workitem` and `crates/brigade-board` in one commit, with `make board-cases`.

## 3. Where the bytes are

One setting of the operator, `--files`:

| `--files` | What it is | What the operator does |
| --- | --- | --- |
| not given | the folder `files/` in the data directory | nothing |
| `/srv/brigade/files` | another folder, on another disk for example | makes the folder |
| `s3://<bucket>/<prefix>` | an S3 bucket, reached by the machine's role | makes the bucket and gives the role its rights on it |
| `off` | no files on this server | nothing |

`brigade-server --check-files` writes, reads and deletes one small file and says what failed, as `--check-trello` does.

- **In the data directory by default**, although the leaning was a folder beside it. The server's user can write there without a step of the operator's, and a copy of the directory then has everything. The price is in the next point.
- **The nightly copy stops the server while it runs**, and gigabytes of files would make that minutes. A kept file never changes, so the pages' lines leave `files/` out of the copy that needs the stop, and copy it afterwards with the
  server running. The order is what makes it right: every file that the copied board names is still there, because nothing goes for 30 days. `server-update.sh` leaves the folder out in the same way. An operator who changes nothing has a
  copy that is right and takes longer.
- **When the place is changed later**, the files would be in the old one. The server notes beside its data which place it keeps files in. When another is named and the old one has files, it does not start and says so: "The files are in the folder /srv/brigade/files. Move them with
  `brigade-server --move-files`, or name that folder again." That command copies every file to the new place, checks each by its print, notes the new place last, and can be run again when it broke off; an operator who moved the folder by hand runs it as well, and it finds
  everything there. It deletes nothing in the old place. With `off` the server starts, gives out no file, and counts none of the 30 days.
- **A bucket is in no copy of the data directory.** The operator's page says so in one sentence, and that a copy of the bucket is the operator's own to set up; and that a machine which reaches S3 through a NAT gateway pays for each GB, where a gateway endpoint costs nothing.
- **Through the server, and by no signed link of S3's:** at AWS both cost the same. A link works for whoever has it until it ends, and it can carry neither `nosniff` nor our policy.
- **S3 with what we have.** Signing a request takes HMAC-SHA256, which `ring` has, and the gateways' HTTPS client sends it: no new crate, about 300 lines. The researcher recomputed the four examples of S3's own pages with plain HMAC, all four right; those and AWS's test
  suite (38 cases, without its `*-normalized` ones) hold it. The one crate worth weighing, `reqsign-aws-v4`, brings 17 packages, and the official SDK 94 and more.
  - The role's pass comes from the instance's own address, `169.254.169.254`, over plain HTTP: the one address besides loopback that this client then speaks plain HTTP to. It is asked with a short time limit, because in a container it can hang. The pass says when it ends;
    a new one is there at least five minutes before. An answer `400 ExpiredToken` asks for a new one, once.
  - The bucket's region is asked of S3 itself. A file goes in one request, which S3 takes up to 5 GB.
  - **A bucket that keeps versions keeps what is deleted.** A file is written once and has one version, so the server deletes by that version, which S3 names with every answer. For that the role needs `s3:DeleteObjectVersion` beside `s3:DeleteObject`. `--check-files` says so when it is missing.
- **Not in the first version:** a store that is like S3 at another company, because it needs a key in a file. The seam is there for it.
- **The disk is never filled.** The folder takes no file that would leave less than 2 GB or a tenth of the disk free, whichever is less, because a full disk ends the server. The refusal says so in words.

**Limits**, each changed with an option of its own:

| | By default | Why |
| --- | --- | --- |
| a file | 25 MB | two and a half times what Trello's free plan takes, and room for a scan or a short film from a phone. The largest on the first real board is 185 KB. A larger one from a paid Trello workspace (up to 250 MB) stays there, with its link |
| a team | 5 GB | the first real board gains up to 110 a month, 66 KB on average: under 100 MB a year. It is there for a fault, not for use |
| a person, in an hour | 250 MB | ten of the largest files. It holds a loop, and it is four times what an account may write in texts |

What the server itself fetches from Trello counts for the team and for no person. A team of that size is well served by the folder.

## 4. Who opens a file, and how a browser is kept from running it

- **Every request asks again** whether the caller may read the team's board, in the app and for a session. A removal ends it at once.
- **Four kinds are shown as pictures**: PNG, JPEG, GIF and WebP, and only when the first bytes say so, whatever the name or the change says. A text opens in place, as below. Everything else, SVG, HTML and PDF among it, is given as a download:
  `application/octet-stream` and `Content-Disposition: attachment`.
- **A text opens in place** when its bytes are UTF-8 with no control characters and it has at most 512 KB. The app fetches it and draws it itself, never the browser as a page: a name that ends in `.md` as a description is drawn, by the same code, which makes text and never
  markup, up to the 65,536 characters of a description; everything else as plain text. An HTML file is then a text like any other.
- **One function answers every request for a file**, its errors and its parts too, so that no address lacks what another has. No type comes from whoever added the file, from its name, or from Trello. The researcher tried eight kinds of file in eleven ways in Chromium, Firefox and WebKit:
  with no protection they ran as the app, with these headers nothing did, and `application/octet-stream` with `nosniff` did the most of it.
- Every answer with a file has `nosniff`, `Cross-Origin-Resource-Policy: same-origin` and a policy of its own, `default-src 'none'; sandbox`, so that a file that is opened by its address alone runs nothing either.
- **`no-store`**, as every page of the app: nothing of a file stays in the browser when somebody signs out. A download is on their machine, as with any download.
- **The server decodes no picture** (ADR 0119 stands). It reads the size of one from its first bytes. A page asks for a picture when it comes into view, and one over 5 MB when somebody presses it.
- **Where a photo was taken** does not leave the browser: the app cuts it out of a JPEG, a PNG and a WebP before it sends it (and makes a JPEG of a HEIC where the browser draws one; of any other kind that may show it, whoever adds it is told), without touching the picture, and keeps only which side is up. A file that a session adds, or that comes from Trello, stays as it is, and
  `docs/security.md` says so.

## 5. A removed file

- **Removed, it is gone for everybody at once**: the app and the commands do not show it, and the server does not give it out, to nobody and by no address.
- **For 30 days it can be put back**, from the work item's history. Then the server deletes the bytes.
- Why not at once: any member's machine can forge a change (`docs/security.md`, section 19). Today a forged one can add to the board and destroys nothing. If a removal deleted the bytes at once, one forged file could destroy a team's files for good.
- What stays longer: the copies of the operator's, as long as they keep them; what somebody downloaded; in a bucket that keeps versions, whatever the role may not delete by version (section 3), until a rule of the bucket ends it.
- A closed work item keeps its files. A team that is removed from the server takes its files along, at once.

How long bytes have had no name is in a small file beside the store. When it is lost, the 30 days begin anew.

## 6. A person and a session

**In the app** (the designer draws it; what it has to do):

[The drawing](files-on-work-items.png) (2026-12-30) settles: files stand under the description and above the comments; pictures in a row, all of one height; everything else a line each; on the board's cards a small clip behind the number, without a count; "Add a file" beside "Edit";
no question before removing, "Undo" at once and "Put it back" in the history; a picture in a text is not shown a second time under "Files"; a text opens over the page as a picture does, and the arrows go through all that opens; the sign before a line says whether a press opens or downloads; the place of a picture is kept from the first moment.

Two sentences are not on the sheet. The hour's bound: "You have added a lot in the last hour. You can go on in 12 minutes.", with the time that the server gives in its refusal; the app then goes on by itself if the page is still open. The disk that has no room left: the same sentence as
for the team's full room.

- Drop a file anywhere on an open work item, paste a picture into a text or onto the work item, or press a button that stands where the other actions stand. A bar says how far it is, and an upload that broke off goes on.
- Pictures stand small in a row and open large with a press; Escape closes. Everything else is a line with name, size, who and when: a press opens a text in the same way and downloads the rest.
- A work item without files looks as it does today, but for "Add a file".
- Remove, with a way to put it back in the same place.
- "What changed", Home and the timeline tell of a file as they tell of a comment.
- In trial at first (ADR 0120), for a whole team.

**For a session:**

```text
brigade work-item file add 41 ./out/report.pdf
brigade work-item file show 41 notes.md           # prints a text, as `show` prints a comment
brigade work-item file get 41 report.pdf          # writes it to a folder of Brigade's and prints the path
brigade work-item file remove 41 report.pdf
```

- `show 41` lists the files, each with its size, kind and who added it. `file show` prints a text of up to 64 KB whole and says when it is longer, because a text beside a card is often a part of it.
- **A fetched file is a teammate's text**: untrusted, whatever its name says. It is written with mode 0600 outside the checkout, under a cleaned name, is never opened or run by Brigade, and goes 7 days after it was last fetched.
- **`add` sends something of this machine to the whole team.** So it takes a regular file inside the checkout or the session's scratch folder alone, follows no link out of them, and refuses a text that has a credential's form.
  It cannot look into a picture or an archive. Within these bounds it needs no word of its user's (`780 d1a2af46`).
- Files go to nobody by Slack, mail or Teams.

**The contracts** (one ADR for the two, and one commit with the adapter, the stand-in and a green conformance run):

- `docs/backend-rest-v1.md`: a new section 3g with two paths, `/v1/file/push` and `/v1/file/read`, and a capability `board.files`. JSON as everywhere, the bytes in base64 in pieces of 512 KB, so that the 1 MiB of a request stays as it is.
- `docs/protocol-v1.md`: two operations, for which the adapter reads or writes the file at a path that it is given, so that no bytes pass over stdout. Section "not in version 1" names attachments today; that line changes.
- An older server does not say `board.files`, and the command says that this server keeps no files.

## 7. From Trello

- **What comes:** the files of open cards. Links come as links. What is attached later follows by the ways that are there: a call, the look each minute, the whole look each hour.
- **A board that is in step already gets its files by the same rule**: the first whole look after the update finds open cards with files that are not here. No press and no second bring. Before it begins, the board's page says how many files and
  how much, with a switch, on by default.
- **An archived card brings none** and says how many it has there, as it does today. Archived later, it keeps what came. Opened again, it brings its own then.
- **Whose:** a file that a member of the board there added. One of anybody else stays at Trello and is counted, as a stranger's comment is.
- **A work item says that a file is here only when it is.** Until then "2 files are on their way", and one that cannot come, because it is too large for this server for example, stands there with the reason and the link to the card.
- **Removed at Trello, it is removed here**, by section 5. Removed here, it does not come again.
- **How it is fetched:** from an address that we make of the card's and the attachment's id, never one that a card gives. Key and token go in a header. With them Trello gave the bytes in the same answer, up to 6 MB **(seen)**. Without them
  it can answer with an address at `files.trello.com` instead (the researcher, on a public board): if that comes, the server follows it once, to that host alone and without the header, and keeps no such address. A file that Trello marks as malicious stays there.
- **The kind** comes from the bytes: Trello named none for 115 of the 141 files that the researcher read, and none for a text of ours **(seen)**.
- One file at a time for a board, within Trello's 100 requests in ten seconds, beside the look for changes and never in its way.
- **A link that is attached or taken away later** has to come too: `From::take` (`brigade-connect`, `follow.rs`) copies no `links` yet, and `go_on` (`arrive.rs`) takes them from the new card, which it should compare first.
- **A link's address is written as a browser sends it**, with every character outside plain ASCII and the apostrophe percent-encoded and the scheme and the host in small letters: a reader leaves out any other (QA on 781). One that still cannot be kept is counted and said, as a comment that stayed there is.
- **Back to Trello** is a step of its own, under the board's own yes. The attachment that Trello then makes is noted with our file, so that it does not come back as a second one.
- **A picture that is sent to Trello becomes the card's cover** when it has none **(seen)**, so the step back sends `setCover=false`, which keeps the cover as it is **(seen)**.

**Jira** is a second module beside Trello's: a list of files, and how one is fetched. Nothing in sections 1 to 6 is Trello's own. With `?redirect=false` Jira gives the bytes in the same answer. Two things differ. A picture in a text there has another id than its file, and only the text as
Jira itself draws it ties the two. And **Jira can restrict a work item or a comment, and its files with it**: we would get what our account may see, so a file could stand here before people who may not open it there. That is a question for the owner before the Jira sync, not now.

## 8. The way back, and a team that moves

- **An older server** starts on the directory: the log and the snapshots have nothing new, and it passes over the folder `files/`. It has the changes that name files and shows none. After the next update all are there again. To be held by
  `tests/stored.rs` and `versions-apart`.
- **With the copy from before the update**, what the board says of files since is pushed again by the members' machines, and the bytes are still there because of the 30 days. The page has to say: do not delete `files/` when you put a copy back.
- **A team that moves to another server** carries its board on the members' machines, and those have no bytes. Without a step of its own a move would lose every file. So the new server takes bytes under an id that the board names, when they have the
  fingerprint that the board gives. Then nobody needs a right for it, `brigade team move` copies them from the owner's machine, and it can be run again. Until it is done, the app says of each such file that it is not on this server yet.

## 9. What `docs/security.md` would say

New:

1. Whoever is let in to the board opens every file on it, people without a session among them, and so does every member's session.
2. Whoever runs the server can open them, and with S3 whoever may read that bucket in the operator's AWS account.
3. How long a file stays: section 5.
4. Files are not checked for malware. The server does not run them and tells the browser not to.
5. A photo can say where it was taken, when it was added by a session or came from Trello.
6. From Trello, the server may call a second host, `files.trello.com`.

Weaker than today:

1. "The command refuses a text that carries a credential's shape": of a file only a text can be looked through, and in the app not before it has left the browser.
2. A forged change can take a file from everybody until somebody puts it back, for at most 30 days, and after that for good. Today what a forged change hides stays in the files of every machine.
3. A session can send a file from its member's machine to the team, where today it can send only text.
4. One account can write more in an hour: 250 MB of files beside the 64 MiB of texts.

Stronger: "Nothing is removed" gets its first exception.

The first and the fourth follow from having files at all, the owner's ask; the second from his answer on a removed file (`780 9b94d0a9`); the third from the advisor's ruling (`780 d1a2af46`). The landing comments quote each sentence with its ruling.

## 10. Decided, before the build

| Question | Answer |
| --- | --- |
| How long is a removed file kept? | "Closed at once, deleted after 30 days": the owner, `780 9b94d0a9`. Turned down: deleted at once, and never deleted |
| May a session add a file without asking its user? | yes, within section 6's bounds: the advisor, `780 d1a2af46` |
| What follows from what is there | who may open a file; that people who were invited may; that any member may remove one, as with a tag; that a stranger's file stays at Trello |

## 11. The work items

| | Title | Shows |
| --- | --- | --- |
| 1 (781) | A work item can name a file | both readers agree on boards with files; older plugins and servers pass them over |
| 2 (782) | The server keeps the files of a team's board in a folder | pieces, limits, the 30 days, the headers, the copy, the way back; ADR; the page of the operator |
| 3 (783) | Add, open and remove a file in the app | in trial, in all three browsers |
| 4 (784) | The server keeps files in an S3 bucket | on the development server; `--check-files`; `--move-files`; the operator's page with the rights and the rule for versions |
| 5 (785) | A session opens and adds a file of a work item | the two contracts, their ADR, the adapter, the commands, the skills |
| 6 (786) | The files of a Trello board's open cards come with it | `Ferry app` with a file, a link and a pasted picture; a board that was in step before |
| 7 (787) | A team that moves to another server takes its files along | two servers, broken off in the middle and run again |
| 8 (788) | A file that is added here goes to Trello as well | under the board's own yes |

- 1, 2 and 3 first, one after the other: they are the thinnest whole, a picture that is pasted, seen and removed on the development server.
- Then 4, 5 and 6 beside each other, one for each lane.
- **A team that comes from Trello needs 1, 2, 3, 5 and 6**, with the folder. 4 is for our development server, and for whoever chooses it later.
- 7 before any release that shows files outside a trial. 8 last.

## 12. What the development server needs

- The role there may list, read and write in the one bucket, by the notes of work item 737. **It may not delete.** Adding and opening can be tried as it is. For section 5 it needs `s3:DeleteObject` and `s3:DeleteObjectVersion` on the prefix `files/`, one line in the
  role's policy, for which somebody signs in as the account's administrator.
- The notes say too that the bucket keeps versions. Section 3 says how a file is deleted there all the same.

## 13. Tried at Trello, 2026-12-30

On the made-up board `Ferry app`, a free workspace, by the server's own account, on a card made for it; all of it was taken away again.

| Tried | Seen |
| --- | --- |
| A picture pasted into a description, in the page | an attachment `image.png`, and in the text `![image.webp](https://trello.com/1/cards/<card>/attachments/<attachment>/previews/<version>/download/image.webp)`: a smaller version's address, on a line of its own at the end |
| The same in a comment | the same form. Each paste makes an attachment of its own |
| The file is removed | the text stays as it was |
| The bytes of three files up to 6 MB, with key and token | 200 with the bytes, the same as were sent; any name may stand at the end of the address. Without key and token 401 |
| The bytes of a smaller version, by the address in the text | 200, WebP |
| A card attached to a card, by the API | a link (`isUpload: false`) with the card's short address as its name and address; nothing on the other card |
| An upload over 10 MB | `413 File too large` |
| A picture uploaded through the API | becomes the cover of a card that has none; with `setCover=false` it does not |
| What an attachment says of itself | name, size, date, who, `isUpload`, `isMalicious`; the kind for a PNG and a PDF, none for a text; a name with accents comes back whole |
| Limits as the board says them | 1,000 attachments a card, 36,000 a board |

Not tried: what a picture's address does after the card moves to another board, because that takes a second board; it names the card and the attachment and no board. And an attachment of somebody who is no member of the board.

**The first real board**, counts alone: 79 open cards, 9 with an attachment, 13 in all: 7 files, 465 KB together, the largest 185 KB (5 Markdown texts, a PNG, a PDF), and 6 links, 4 of them to another card. No picture in a text. 35 to 110 are added a month.

## 14. As built

What the server of 782 does otherwise than the sections before say, or more exactly (ADR 0132):

- **The place** is known by a mark, the same one in the folder and in `file-place.json` in the data directory. The nights are counted in the folder, beside the files. A folder that was moved by hand has it still, so its new path is enough. `--check-files` and `--move-files` come with the bucket (784).
- **The 30 days** are nights that the server counts, and a file goes in the first one after the thirtieth. A night on which the server was off, or the team's board could not be read, does not count.
- **An answer has the whole file**: no part of one can be asked for. A download that breaks off begins anew.
- **Unfinished pieces** go after two days, and not after 30.
- **A small file counts** in the hour as at least a four-thousandth of the bound.
- **A server without the app opens no folder and counts no night.** A session has none there either (785, ADR 0134): what turns files on for a team is the app's.
- **The act** is `files`, with what it adds, removes and puts back; an added work item, an edit and a comment take files along, for what is pasted into a text. The server fills in what a file is, whatever the app says of it.

What the bucket of 784 has besides (ADR 0135):

- **The server's own disk has a part in it**: the pieces of an upload and up to 1 GB of the files that were asked for last, in `file-state/` in the data directory. The nights are counted in the bucket, so that a copy of the data directory brings no old count. A download out of the bucket begins once the server has the whole file.
- **Two servers on one prefix**: the last one that started deletes, the other says in its log that it does not.
- **`--move-files`** goes on where it broke off. The place that was left still has the mark, so `file-place.json` names it, and no server starts there until the files are moved back.
- **The bucket's name has no dot in it**, because its host name would not fit the certificate.

How a team that moves takes its files along (787, ADR 0136):

- **The server says which files it lacks** (`/v1/file/missing`), so the command keeps no list, and any machine of the team can go on with a copy.
- **All work items have to agree** on the fingerprint of a file before its bytes are taken: a forged change that names the file once more cannot bring another one in its place.
- **Removed files stay behind**, and the command says how many before it asks. Small versions are not copied: the app shows the picture itself.
- **Without the trial on the new server nothing is copied.** The command says what to turn on, and is run again.

What 786 does otherwise than section 7 says, or more exactly (ADR 0133):

- **A board that is in step already** gets its files a day after an owner had the notice in front of them, and not at the first whole look after the update. Where they are more than there is room for, with those that the team's other boards still have to come, an owner is asked, and the last tenth of the room stays free.
- **No answer to another address is followed.** Trello gave the bytes in the same answer each time that we asked, also of a smaller picture. If it ever answers with `files.trello.com`, such a file reads "Trello does not give it", and then the step is built.
- **What there is to do is worked out anew each time**, from what the last look saw and the board as it stands (`to_do`, in `brigade-connect/src/attached.rs`), so nothing is kept of what waits. A file that Trello does not give is asked for again for a day.
- **Both parts in trial have to be on**, "Trello" and "Files".
- **The drawing** is `files-from-trello.png` beside this file.

What 788 does otherwise than section 7 says, or more exactly (ADR 0137):

- **A yes of its own.** The board's own yes covers files only where the owner had read that. One from before carries none, and nothing that was added before the yes goes.
- **`went`** on a file of the board is its id on the card. The server writes it, it is nobody's act and no news. A file with it does not come back as a second one, and a text from there that shows it by its address shows the one here.
- **What there is to do is worked out anew each time**, as for those that come (`gives`, in `brigade-connect/src/attached.rs`), and the card is read before anything is done to it.
- **A removal follows the board's yes for changes**, not the switch of the files, and reaches an archived card.
- **The body of an upload** is the form's lines before and behind the file, which goes from the disk as it is read (`Between`, in `outbound.rs`). With the bucket (784) the file is brought to the disk first.

Since 799 a work item that gets its card takes all its files along (ADR 0151): `along`, in what is remembered of a board (`brigade-connect/src/back.rs`), says for which cards.

## 15. Open

- The page Trello with how many files there are, how much, and the switch: the designer draws it for the sixth work item. Before it begins the server knows, from one look at the board: how many files the open cards have and their size together, how many are too large, how many are a
  stranger's, and how many links.
