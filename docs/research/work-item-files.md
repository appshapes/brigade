# Files on work items: Trello's and Jira's attachments, S3, serving files safely, and where they are kept

Roadmap item 780, for its plan (`.context/plans/files-on-work-items.md`). Every page was read on **2026-12-30**, without
signing in to anything. So this page is what the vendors write, and what others report, **but for what is marked "seen",
"tried" or "measured"**; the first lines of each part say what that was. Prices, limits and versions are those of that day.

How to read a claim:

- **[T3]** means it was read there; the list is in [Sources](#sources). T is Trello, J Jira, S is S3 and the crates, W the
  serving of files, K the keeping of files.
- **Contradiction** means that a page says one thing and another page, or a try, says something else.
- **Inferred**, "my reading" and "my conclusion" mean that no page says it in so many words.

| Part | The question | The answer in one line |
| --- | --- | --- |
| [1](#part-1-trellos-attachments) | How do a Trello card's files come along? | With key and token in a header; the kind has to be told from the bytes; a pasted picture is an ordinary attachment |
| [2](#part-2-jira-clouds-attachments) | And Jira Cloud's? | With `redirect=false` in one answer; the picture in a text has another id than the attachment |
| [3](#part-3-s3-from-rust-and-its-own-traps) | Can a small server speak to S3 without a new crate? | Yes; in a bucket that keeps versions, a delete removes nothing by itself |
| [4](#part-4-serving-peoples-files-from-the-apps-own-address) | Is a second domain needed? | Not while four kinds of picture are shown and everything else is a download |
| [5](#part-5-where-files-are-kept-and-what-each-way-costs) | A folder or a bucket, through the server or by a link? | A folder unless the operator chooses; through the server costs the same at AWS |

Each part ends with what was not read or tried.

## Part 1: Trello's attachments

**Seen** here is Trello's own public board "Trello Development Roadmap" (174 open cards, 220 attachments, 141 of them
uploaded files), read through the API without a key or a token. **Tried** is what the session that wrote the plan did
on the same day with key and token, on a made-up board of a free workspace.

### What a plan must not get wrong

1. **The bytes need the key and token in the `Authorization` header.** In the address they are refused.
2. **One developer reports that an OAuth 2.0 pass is refused for the bytes** (key and token work). No page of Trello's
   says either way.
3. **`mimeType` is often empty**: *seen* on 115 of 141 uploaded files. The type has to be worked out by us.
4. **Without key and token, on a public board, a redirect comes back and not the file** (*seen*). It leads to another
   host with a signed address that lives for minutes, not an hour. With key and token the bytes came in the same
   answer (*tried*, up to 6 MB). Be ready for both.
5. **The event for a removed attachment has only its id and name**, no address and no size.
6. **A picture pasted in a text is an ordinary attachment, and the text has the address of a smaller version of it**
   (*tried*). No page says so. The address names the card and the attachment.
7. **A picture that the API uploads becomes the cover** of a card that has none, unless `setCover=false` is sent (*tried*).

### Kinds, and what the API returns

One kind of object, and `isUpload` tells the two apart [T1] [T2].

| | Uploaded file | Link |
| --- | --- | --- |
| `isUpload` | true | false |
| `url` | `https://trello.com/1/cards/{card}/attachments/{id}/download/{fileName}` | the address linked to |
| `bytes` | a number | null (*seen*) |
| `mimeType` | the type, or null (*seen*: 26 `image/png`, 115 null) | empty text (*seen*) |
| `previews` | for a picture: smaller versions, each with `url`, `bytes`, `width`, `height` | empty in what I saw |

- Documented fields: `id`, `bytes`, `date`, `edgeColor`, `idMember`, `isUpload`, `mimeType`, `name`, `pos`,
  `previews`, `url`; `fileName` stands in the page's example [T1].
- *Seen*, not documented: `isMalicious`, `aiSummary`, `agentType`, `sourceView`.
- `name` can be changed by people; `fileName` is the one to build the address from [T3].
- **A card as an attachment** is a link whose `url` is the other card's address. The help page says it "create[s] a
  link between both cards" [T4]. The API has no kind for it, but a card's `badges.attachmentsByType.trello` counts
  `board` and `card` (*seen*, both 0 on the board I read). *Tried*, by the API: `isUpload` is false, name and address
  are the short address of the other card, and nothing appears on the other card.
- Files from Google Drive, Dropbox, Confluence and Jira are links too: they "simply store links to those web pages"
  [T4].
- `GET /1/cards/{id}/attachments` lists them. Asking for the cards with `attachments=true` brings them along [T1]
  [T5].

### Fetching the bytes

- `GET https://api.trello.com/1/cards/{card}/attachments/{id}/download/{fileName}` with
  `Authorization: OAuth oauth_consumer_key="{key}", oauth_token="{token}"` [T3].
- **Since when:** Trello announced on 2020-12-09 that key and token in the address would stop on 2021-01-25, first for
  one enterprise after another [T3]. The help page has the general date: "Effective December 1, 2023, all uploaded
  attachments will check for user authorization" [T4].
- **A plain address** (no header): on a card that isn't public, 401 "unauthorized permission requested" (*seen*). On a
  public board it opens for anyone [T4] (*seen*).
- **What comes back without key and token** (*seen*, 2026-12-30, public board): 302 to `https://files.trello.com/…`
  with a signed address. The one I got was valid from 20:39:59 to 21:00:00 UTC, fetched at 20:45:32: 14 minutes were
  left. The announcement of 2020-12 says the call "will return the hosted file" and does not mention a redirect; the
  one of 2020-08 said a redirect valid for 1 hour [T3] [T6]. So follow the redirect at once, never keep that address,
  and don't send our `Authorization` header on to the second host.
- **With key and token** (*tried*): 200 and the bytes, for three files up to 6 MB. Any name may stand at the end of
  the address.
- At the second host (*seen*): `content-type: image/png`, `content-length`, `accept-ranges: bytes`, no
  `content-disposition`.
- The previews have addresses of the same form (`…/previews/{id}/download/{fileName}`) and the same rules [T6].
- **OAuth 2.0:** a developer wrote on 2026-10-20 that the download "kept answering 401" with it, also with the write
  scope, and that key and token "downloaded the same attachments" [T7]. I found no second report and no answer of
  Trello's.
- For showing a file to others Trello's staff say: "your client should download a local copy of the file and then
  manage access appropriately" [T3].

### Limits

- 10 MB for each file; "paid members have a 250 MB file upload limit per attachment". No limit on the total in any
  plan. Links have no limit [T4].
- Whether "paid" hangs on the person who uploads or on the board's workspace: the page says "members"; not settled.
  Community answers say the board's workspace.
- *Seen* on the public board: at most 1,000 attachments on a card (warning at 800) and 36,000 on a board. The
  documentation's examples have 950 and 34,200 [T1] [T8]. Read `limits` from the card or the board; don't write the
  number down.
- Trello's limit is on uploading. I found none on fetching beyond the general rate limits.

### Actions and webhooks

- `addAttachmentToCard`: `data.attachment` has `id`, `name`, `url`, and for a picture `previewUrl` and `previewUrl2x`
  (*seen*). No `bytes`, no `mimeType`, no `isUpload`: call the API for those.
- `deleteAttachmentFromCard`: `data.attachment` has `id` and `name` only (*seen*).
- Webhooks: adding is sent for board, card, list and member; removing is **not** sent to a webhook on a list [T9].
- Removing a file: "Deleting the attachment in Trello permanently removes the file from Amazon S3. Deleting a card
  will also delete any files attached to that card." [T4] Archiving a card isn't mentioned there.
- I found no action for a renamed attachment.

### A picture in a description or a comment

- **No page of Trello's describes the stored form.** The editor's page says that its button lets you "attach a file or
  image to the card while simultaneously inserting a link to that file within the paragraph" [T10].
- A forum thread shows the form people write: `![text](address of the attachment)` in the Markdown, the address being
  the one of a picture attached to the card [T11].
- *Tried:* a picture pasted into a description becomes an attachment `image.png`, and the text has
  `![image.webp](https://trello.com/1/cards/{card}/attachments/{id}/previews/{version}/download/image.webp)`, on a
  line of its own. In a comment it is the same, and each paste makes an attachment of its own. When the file is
  removed, the text stays as it was.
- So: card and attachment can be read from the address, so our side can point the text at its own copy. A plain
  address in the text shows a broken picture to anyone without a Trello sign-in. After a move to another board or a
  copy of a card, the address may name another card: not found out.
- An outside picture (`![…](https://elsewhere/…)`) is possible too [T11] and is not an attachment.

### Covers

- `cover` on the card: `idAttachment`, or `color`, or `idUploadedBackground`; `size` (`normal`, `full`), `brightness`,
  `edgeColor`, and `scaled`, a list of smaller versions with addresses of the same `/previews/…/download/` form
  (*seen*).
- A cover from an uploaded picture is therefore **an attachment that is listed anyway**.
  `GET …/attachments?filter=cover` gives just that one [T2].
- "Card covers aren't available for image files that are linked via a link" [T4]. An uploaded picture becomes the
  cover by itself [T4], so a file we send to Trello may change how its card looks. For the API, `setCover` is false
  unless it is sent [T2]. **Contradiction:** *tried*, a picture uploaded through the API without it did become the
  cover of a card that had none. With `setCover` sent as false it did not, in the address and as a field of the form alike.
- Pictures from Unsplash can be covers with only an address, `https://images.unsplash.com/…` [T2].

### Uploading through the API

- `POST /1/cards/{id}/attachments`, `multipart/form-data`, with `file`; or `url` (http or https) for a link. `name`
  and `mimeType` up to 256 characters each, `setCover` [T2]. Scope for OAuth 2.0: `write:board:trello` [T2].
- Send `mimeType`: many files are seen to have none. *Tried:* Trello names the kind of a PNG and a PDF, and none for a
  text.
- One file a call. There is no call to change an attachment (only add, read, delete), so a new version is a new
  attachment with a new id [T2].
- The size limits above are written for people's uploads. What the API answers for a file that is too big is not
  documented. *Tried*, in a free workspace, over 10 MB: `413 File too large`.
- An upload is an `addAttachmentToCard` action by the account of our token, so it comes back to us as an event:
  remember the id from the answer.
- **Scanned for malware** since the week of 2025-04-01. A marked file gets a warning; "We do not remove the ability
  for you to download the attachment", and the mark can come a little later [T12]. `isMalicious` is the likely field
  for it (inferred). One user reports a false alarm on that page.

### Not read or tried

- The bytes with an OAuth 2.0 pass; the one report stands alone.
- What the address of a picture in a text does after the card moves to another board.
- An attachment of somebody who is no member of the board.
- Whether `setCover` sent as false keeps a card without a cover.
- A file over 250 MB, and which plan's limit counts when the person's and the workspace's differ.

## Part 2: Jira Cloud's attachments

**Seen** here is Atlassian's own public Jira site `ecosystem.atlassian.net`, read without a sign-in: 19 of its newest
work items with attachments. Nothing was uploaded. Jira Data Center is not covered.

### What a plan must not get wrong

1. **The picture in a text and the attachment have two different ids.** The text (ADF) has a Media Services id, a
   UUID; the attachment has a number. No documented call turns one into the other.
2. **The rendered HTML bridges them for pictures** (*seen*: 16 of 16 pictures in descriptions). It isn't promised, and
   there is an open bug for files shown inline.
3. **An app with OAuth 2.0 gets no event of its own for an attachment.** It has to read the change of the work item.
4. **Jira answers with a redirect, but can be told not to**: `?redirect=false` gives the bytes in the same answer.
5. **An upload needs the header `X-Atlassian-Token: no-check`** and the form field must be called `file`.
6. Attachments in private comments follow that comment's restriction, so what our account can read may be more than
   what every teammate may see.

### Kinds, and what the API returns

- Only uploaded files are attachments. Links to Confluence, Loom or the web appear "together in a single Attachments
  section" on the screen [J1], but the attachment object has no kind and no field for a link [J2]. Links are most
  likely the separate "remote links" (inferred).
- Fields: `id`, `filename`, `author`, `created`, `size`, `mimeType`, `content` (address), `thumbnail` (address),
  `self` [J2]. They come with the work item (`fields=attachment`) or from `GET /rest/api/3/attachment/{id}`. *Seen:*
  the id is text in the first and a number in the second.
- `mimeType` was filled in on all I looked at. A `.har` file had `text/plain` (*seen*), so don't take the type as
  proven.
- A file can be renamed by people [J1].

### Fetching the bytes

- `GET /rest/api/3/attachment/content/{id}`: 303 with `Location`, or with `redirect=false` the bytes directly; `Range`
  works [J2].
- Scope `read:jira-work` (or the granular `read:attachment:jira`). The account needs "Browse projects" and any
  issue-level security [J2].
- *Seen:* the redirect goes to `https://api.media.atlassian.com/file/{UUID}/binary?token=…`, and its token was valid
  for 10 minutes. With `redirect=false`: 200, `content-type`, `content-length`, `content-disposition: attachment`,
  `x-content-type-options: nosniff`.
- For us `redirect=false` is the simpler one: nothing to follow, no second host to allow.
- `GET /rest/api/3/attachment/thumbnail/{id}` gives a small picture, with `width` and `height` [J2].
- With an OAuth 2.0 pass the calls go through `https://api.atlassian.com/ex/jira/{cloudId}/…`. The documentation lists
  the scopes for the content call, so it is meant to work; I haven't tried it.

### Uploading and removing

- `POST /rest/api/3/issue/{key}/attachments`, `multipart/form-data`, one or more parts called `file`, header
  `X-Atlassian-Token: no-check`. Scope `write:jira-work`; the project permission "Create attachments" [J2] [J3].
- The answer is the list of attachments made, with their ids.
- 413 when a file is over the size limit, more than 60 files are sent at once, or the work item's count is full [J2].
- `DELETE /rest/api/3/attachment/{id}`: "Delete own attachments" is enough for what our account uploaded [J2].
- File names can't have `\ / " % : $ ? *` [J1]. The page says this for people's uploads; what the API does with such a
  name isn't said.

### Limits

- One file: 1 GB unless an admin changed it, at most 2 GB [J3]. Read it: `GET /rest/api/3/attachment/meta` gives
  `enabled` and `uploadLimit` in bytes [J2] (*seen*: 100 MB on the public site).
- 2,000 attachments on a work item [J1] [J4].
- All files together: Free 2 GB for an app, Standard 250 GB, Premium unlimited [J3].
- The new limit of 500 MB for a work item leaves out the attached files [J4].
- An admin can turn attachments off altogether [J3].

### Webhooks

- Events `attachment_created` and `attachment_deleted` exist [J5], but **not among those an app can register through
  the API**. That list has the work item, comment, property, sprint and version events [J5]. An admin's own webhook
  can have them.
- They have two holes: files added in the "create" dialog send no `attachment_created` (they stand in
  `jira:issue_created`) [J5], and a developer reported in 2021 that the event didn't say which work item it belonged
  to [J6].
- **Use `jira:issue_updated`.** *Seen* in the change history: field `Attachment`, `to` = the attachment's id and
  `toString` = its name when added. For a removed one I expect `from` and `fromString`; I had no example. That the
  webhook's `changelog` has the same item is likely, not tried.
- Webhooks over 25 MB aren't delivered [J5].

### A picture in a description or a comment

In ADF [J7]:

    {"type":"mediaSingle","content":[{"type":"media","attrs":{"type":"file","id":"12476811-4240-47c1-bae3-bf1c77b889a7","collection":"","alt":"image-20261218-075647.png","width":1725,"height":516}}]}

- `id` is "the Media Services ID" [J7]; there is no public way to that service. `alt` had the file's name for pictures
  (*seen*), and there was none for a file in a comment (*seen*). Names can be double.
- A file in the running text is `mediaInline`, a group of files is `mediaGroup`.
- **Reading, from the UUID to the attachment.** Ways, best first:
  1. Ask for `expand=renderedFields` (for comments `renderedBody`). *Seen:*
     `<img src="https://…/rest/api/3/attachment/content/418762" alt="…">`, in the same order as the media nodes, 16 of
     16. For a file in a comment the link had both ids: `data-media-services-id="0f99650f-…"` and
     `href="/rest/api/3/attachment/content/415720"`. Known bug, open: a file shown inline in a description gives
     `<span class="error">[^UUID]</span>` instead [J8]. *Seen:* 3 such errors among the 19 work items.
  2. Ask for each attachment's content without following: the redirect's address has the UUID. *Seen:* it matched the
     text's id in the 3 I compared. Atlassian doesn't document it, and Atlassian's request to give the attachment's id
     in the text is open [J9].
- **Writing a picture into a text:** upload first, take the UUID from the redirect, then write the media node with
  `"collection": ""`. Developers do this [J10]; it is undocumented. Version 2 of the API takes `!file.png!` in wiki
  markup, but a picture named in the text before it is uploaded stays grey [J11].
- ADF's published schema also has a media node of type `external` with a `url` [J12]; the documentation page names
  only `file` and `link` [J7]. It would show a picture from our address, for anyone who can open that address.

### Not read or tried

- The bytes with an OAuth 2.0 pass or a service account.
- The `changelog` of a webhook when a file is removed.
- The answer for a file name with forbidden characters.
- Whether the malware mark (Atlassian scans new files in Jira too [J13]) can be read through the API: no field in the
  documentation.

## Part 3: S3 from Rust, and its own traps

**Measured** here is what was run on this side: the signatures, and the crates in a scratch copy of the server's
workspace as `master` had it on that day. Nothing was made at AWS, and no signed request was sent.

### Short answers

1. **Signing by hand with `ring` holds up.** Nothing I found argues against the cryptography. I recomputed all four of
   S3's published header examples with plain HMAC-SHA256 and got AWS's signatures, 4 of 4 (measured, [S1]). What
   argues against it is the rest: encoding, the pass's renewal, retries and error answers become yours to write and
   test.
2. **No candidate is free under `deny.toml`.** The smallest that also reads the machine's role is `reqsign-aws-v4`: 17
   new packages in the lock file, no second version of anything, only licences already allowed. It has no HTTP client
   and no cryptography of its own: you supply both.
3. **250 MB in one PUT is allowed** (the limit is 5 GB [S2]). AWS advises multipart from 100 MB up [S3]; that is
   advice, not a limit.
4. **In a bucket that keeps versions, a plain delete removes nothing.** The bytes stay, and stay billed, until the
   version itself is deleted or a lifecycle rule removes it.

### 1. The crates, measured in a copy of the server's workspace

Each was added with `cargo add -p brigade-server`; then the lock files were compared and
`cargo deny check bans licenses` was run with that day's `deny.toml`. The lock file had 121 packages. "Lock" counts
every target; "refused" is what cargo-deny refuses for not being on the list.

| Crate (version cargo chose) | New in the lock | Refused | Second versions | Licence refused | Reads the machine's role |
|---|---|---|---|---|---|
| by hand, `ring` | 0 | 0 | none | none | you write it |
| `reqsign-aws-v4` 4.1.0, Apache-2.0 | 17 | 14 | none | none | yes, IMDSv2 [S4] |
| `rusty-s3` 0.12.0, only the feature `rustcrypto`, BSD-2-Clause | 44 | 41 | `synstructure` | none | no: keys are passed in; it can parse the pass's JSON [S5] |
| `rusty-s3` 0.12.0 with defaults | 48 | 45 | `synstructure` | none | the same |
| `aws-sigv4` 1.3.8, Apache-2.0 | 33 | 33 | `http` 0.2, `http-body` 0.4 | none | no, it signs only |
| `aws-sdk-s3` 1.122.0, few features, without `aws-config` | 94 | 88 | `http`, `http-body`, `synstructure` | `foldhash` (Zlib) | only with `aws-config`, which adds more |
| `object_store` 0.14.2, feature `aws`, MIT/Apache-2.0 | 135 | 98 | `getrandom`, `synstructure`, and more | none | yes, IMDSv2 [S6] |

- Cargo chose older versions of the AWS crates than today's (1.8.0 and 1.168.0 on crates.io), I think because the
  workspace says `rust-version = "1.89"` and `aws-sigv4` 1.8.0 needs 1.94.1.
- `rust-s3` 0.39.2 (MIT) was only resolved by itself, not in the workspace: 138 packages, `aws-lc-rs` as a second
  cryptography library, and licences that `server/deny.toml` does not allow (MPL-2.0, CC0-1.0). Its credentials crate
  does speak IMDSv2 [S7].
- `rusty-s3` must be given one of three cryptography libraries (`rustcrypto`, `aws-lc-rs`, `graviola`) or it does not
  compile. `ring` is not one of them.
- `object_store` by itself also brings `reqwest` and `aws-lc-rs`; the AWS SDK brings `sha2` and `hmac` even with few
  features.
- Every one of these was released within the last three months (crates.io).
- **Between "by hand" and `reqsign`** (my reading): `reqsign` would save the signature and the pass, not the HTTP, the
  XML of a listing or the retries, and it can also use the older IMDSv1, but only where that is allowed [S4]. For five
  calls with keys you choose yourselves, by hand is reasonable.

### 2. Signing: where the examples are, and what goes wrong

**Examples to test against**
- **S3's own, use these first** [S1]: GET object, PUT object, GET bucket lifecycle, list objects, each with canonical
  request, string to sign and signature. The page has moved: the old address under `/AmazonS3/latest/API/` now only
  forwards to a welcome page; the text is under `/AmazonS3/latest/developerguide/`.
- **The general test suite** lives in `awslabs/aws-c-auth`, `tests/aws-signing-test-suite/v4`: 38 cases, Apache-2.0,
  each with the request, canonical request, string to sign and signature [S8]. I recomputed
  `get-vanilla-with-session-token` (match, measured). The old documentation page of the suite is gone.
- **Not every case of the suite is S3's.** Its `*-normalized` cases tidy the path; S3 says "You do not normalize URI
  paths" [S1]. Take the `-unnormalized` ones.
- **None of S3's four examples has a session token**, and a role's pass always has one. Only the suite's case covers
  it.

**Traps**
- `x-amz-security-token` must be sent and signed when the pass is a role's [S1].
- Encode every byte except letters, digits, `-`, `.`, `_`, `~`; a space is `%20`, never `+`; hex in capitals; `/`
  stays in a key's path but is encoded in the query. AWS advises writing this function yourself, since standard ones
  differ [S1]. With keys that the server makes itself it hardly matters; a prefix that the operator writes is another
  matter.
- `x-amz-content-sha256` is needed on every request. For a PUT it is the body's SHA-256, known before the first byte
  goes out, or the word `UNSIGNED-PAYLOAD` [S1]. With the hash S3 checks the bytes for you. Files that arrive in
  pieces and land on disk first can be hashed on the way.
- The clock: too far off gives `403 RequestTimeTooSkewed`; a pass that ran out gives **`400 ExpiredToken`**, not 403
  [S9]. Treat that one as "fetch the pass again, try once more".

### 3. The role

| To do | Permission | On |
|---|---|---|
| read, or read a part (`Range`) | `s3:GetObject` | `arn:aws:s3:::<bucket>/<prefix>/*` |
| write | `s3:PutObject` | the same |
| delete (in a versioned bucket: hide) | `s3:DeleteObject` | the same |
| delete one version for good | `s3:DeleteObjectVersion` | the same |
| list | `s3:ListBucket`, narrowed with the condition `s3:prefix` | `arn:aws:s3:::<bucket>` |
| give up a multipart upload | `s3:AbortMultipartUpload` | the objects |

Sources [S10][S11][S12].

- **Without `s3:ListBucket` a missing object answers 403, not 404** [S13]. A server without it cannot tell "gone" from
  "not allowed".
- A bucket encrypted with a KMS key of the customer's own needs KMS permissions too; I did not go into that.

### 4. Deleting where versions are kept

- A DELETE without a version id "inserts a delete marker"; the object then reads as gone, and the bytes stay [S12].
- To remove them: DELETE with `versionId`, needing `s3:DeleteObjectVersion` [S12], or a lifecycle rule
  `NoncurrentVersionExpiration` with `NoncurrentDays` [S14]. The rule is the operator's to set and gives the server no
  more power.
- Delete markers are billed too, though little [S15].
- **So "deleted after 30 days" is not true by itself on such a bucket.** Either the operator's page asks for the
  lifecycle rule and states the sum (30 days and the rule's), or the server deletes versions. This touches what
  `docs/security.md` would promise.
- `PutObject` returns `x-amz-version-id` on such a bucket; keep it if the server is ever to delete versions.

### 5. One upload of 250 MB

- "You can send a PUT request to upload an object of up to 5 GB in a single operation" [S2]. Multipart: parts of 5 MiB
  to 5 GiB, up to 10,000 [S16].
- The cost of one PUT: a break in the connection means all of it again. Inside one region that is seconds. A limit of
  100 MB a file sits right at AWS's advice.
- Multipart left unfinished keeps billing until it is aborted, or a lifecycle rule `AbortIncompleteMultipartUpload`
  clears it. One PUT has no such leftover.
- `If-None-Match: *` makes a PUT fail when the key exists, and needs no more than `s3:PutObject` [S17]. It fits keys
  that are never rewritten; a retry after a lost answer then gets `412`, which means "it is there". In a versioned
  bucket it looks at the current version only [S17].
- S3 is strongly consistent: a read or a listing after a PUT or a DELETE sees it [S18]. No waiting is needed.
- A listing gives at most 1,000 keys an answer, then a continuation token [S19].

### 6. The machine's pass

- Get a token first (`PUT /latest/api/token`, at most 21,600 seconds), then the role's name, then the pass, with
  `Expiration` in it [S20][S21].
- **How long it lasts:** the page on roles gives no number. S3's page on signed links says "typically 6 hours" [S22].
  Read `Expiration`, never assume.
- **Renewal:** "We make new credentials available at least five minutes before the expiration of the old credentials"
  [S21]. So begin asking about five minutes before the end, keep using the old one until a new one comes, and do not
  take the same answer twice for an error.
- **In a container the token request may simply hang:** the answer may travel one network hop only, by default [S20].
  The operator raises `http-put-response-hop-limit` to 2. Elsewhere than EC2 the address does not answer. Give it a
  short time limit and an error that says both.
- **AWS's own warning** [S21]: a service that fetches addresses for its users can be made to fetch the pass. The
  server must never fetch a user's URL without refusing `169.254.0.0/16`. This matters for bringing attachments from
  Trello or Jira: follow a redirect only to names you expect.

### 7. The bucket's region

- **Ask S3, unsigned:** `HEAD https://s3.amazonaws.com/<bucket>` answers with `x-amz-bucket-region` whatever the
  permissions and whichever region is asked [S23]. Measured on two public buckets of others, with no signature: `403`
  with the header from the general address, `301` with the header from another region's address. A name that does not
  exist: `404` and no header.
- So a server can learn it at start with no permission; `s3:GetBucketLocation` is not needed.
- `placement/region` in the instance's metadata [S24] is the machine's region, which need not be the bucket's.
- A wrong region in the signature is refused; I know it as `400 AuthorizationHeaderMalformed`, though the page of
  errors [S9] explains that code only as "not valid". Do not follow a 301 with the old signature: the region and the
  host are both signed.
- Path form (`s3.<region>.amazonaws.com/<bucket>/<key>`) works for every bucket name. In the host form "the SSL
  wildcard certificate matches only buckets that do not contain dots" [S25].

### Not read or tried

- No page gives the pass's length as a promise; "typically 6 hours" is the only number.
- The signing of a PUT with a role's token is in no published S3 example, and it was not tried.
- I did not build or run any of the crates; their role support is read from source.
- How often S3 answers `503 SlowDown` for a small server is written nowhere; a few retries with a growing pause are
  needed all the same.

## Part 4: serving people's files from the app's own address

**Tried** here ran against a small server on localhost, on a Mac. "The plan's headers" are those of the plan for files
on work items: `Content-Type: application/octet-stream` and `Content-Disposition: attachment` for everything but four
kinds of picture told by their first bytes (PNG, JPEG, GIF, WebP), and on every file
`X-Content-Type-Options: nosniff`, `Cross-Origin-Resource-Policy: same-origin`,
`Content-Security-Policy: default-src 'none'; sandbox` and `Cache-Control: no-store`.

### The short answer

**I found no way around the plan's headers in today's Chromium, Firefox or WebKit**, neither in what I read nor in
what I tried. Google says the same of nearly this set (its `Cross-Origin-Resource-Policy` is `same-site`): for
pictures and downloads "this can now be safely done without an isolated sandbox domain" [W1].

What a second domain would still add, by Google's own words [W1]:
- protection where the browser's own process is broken into, or against Spectre-like reading of memory. CSP `sandbox`
  is called "likely a sufficient solution" only if those are "outside of your threat model". That sentence is about
  active content (HTML, SVG), which the plan never shows;
- less phishing, "since resources are clearly segmented onto an isolated domain".

It costs something too: the app's cookie does not go there, so files need addresses that are themselves the key, or a
second sign-in [W1].

### The three layers, tried one at a time

Eight kinds of file with a script or a style in them: HTML, SVG, XHTML, XML with XSLT, JavaScript, CSS, and GIF
beginnings followed by HTML or by JavaScript. Eleven ways in: opened by address, `iframe`, `object`, `embed`, an
`iframe srcdoc` holding those three, `script`, `import()`, stylesheet, worker, service worker, a link to a new tab.
Chromium 161, Firefox 162.0.1, WebKit 27.2 (Playwright 1.66.1's builds, headless). The page that did the embedding had
a loose policy on purpose.

| Headers on the file | What ran |
|---|---|
| none but the file's true type (control) | HTML, SVG and XHTML ran as the app's origin in all three; XSLT in Firefox and WebKit; JavaScript, CSS and the service worker in all three |
| **the plan's whole set** | **nothing, in all three** |
| the plan's without `Content-Disposition` | nothing, in all three (still downloaded) |
| only `application/octet-stream` and `nosniff` | nothing, in all three (still downloaded) |
| the plan's policy, but the file's **true type** and no disposition | no HTML, SVG, XHTML or XSLT ran. **JavaScript still ran as a script and registered as a service worker, and the CSS applied** |

- **So the fixed type carries the most weight.** A policy on a script or a stylesheet does not protect the page that
  loads it. The type must never come from the uploader, from the file's name or from the provider the file was brought
  from.
- XSLT did not run in Chromium even in the control, so that cell says nothing.
- The app's present policy (`default-src 'none'`, `script-src 'self'`) already forbids it to embed `iframe` or
  `object`. Note that `script-src 'self'` allows any JavaScript on its own address: `octet-stream` with `nosniff` is
  what keeps an uploaded file from being that.

**The app's own use works in all three:** a PNG shows in `<img>` and in a tab of its own; it is refused to a page of
another origin (`Cross-Origin-Resource-Policy`; without it, it showed); a link downloads, though the answer's policy
says `sandbox`; `filename*=UTF-8''r%C3%A9sum%C3%A9.html` arrives as `résumé.html`. An SVG sent as `octet-stream` does
not show in `<img>`: SVGs are downloads, as planned.

### Attachments have been ignored before: known cases

| Case | Where | Would the plan have held? (my reading) |
|---|---|---|
| CVE-2025-6430: `attachment` ignored in `embed` and `object` [W2] | Firefox before 140 | yes: the type is `octet-stream` |
| CVE-2024-10461: ignored for `multipart/x-mixed-replace` [W3] | Firefox before 132 | yes: that type is never sent |
| CVE-2025-55030: ignored "for some MIME types" [W4] | Firefox for iOS before 142 | probably; the types are not named |
| CVE-2011-3426: attachments ran as if inline [W5] | Safari before 6 | not known |
| CVE-2022-34468: `sandbox` without `allow-scripts` got round by a clicked `javascript:` link [W6] | Firefox before 102 | yes: its example needs a shown HTML document and `allow-same-origin` |
| CVE-2021-43543: `sandbox` escaped "by embedding additional content" [W7] | Firefox before 95 | yes: no HTML is shown |

A Chromium report of 2025 about `srcdoc` [W8] is no bypass: there the page itself fetches the file and writes it into
itself.

**Apple's embedded web view, inside other apps** (a report of 2026-09-15 [W9]): a default `WKWebView` shows an
attachment instead of saving it. Tried here on macOS 26.6.1 with a minimal program:
- true type with `attachment`: the file **was shown**, and its script did not run (the report says that in rare cases
  it can);
- `octet-stream`, with or without `attachment`: **not shown at all**.

So the plan holds there too, and again through the type. I did not try iOS.

### What other products do

| Product | Shown in the page | Everything else | Same address? |
|---|---|---|---|
| Mattermost [W10] | JPEG, PNG, BMP, GIF, TIFF, WebP, some video and audio | download; HTML and JavaScript become `text/plain`; `nosniff`; `frame-ancestors 'none'` | yes |
| GitLab [W11] | pictures but SVG, text as `text/plain`, video, PDF, all by content | download as `octet-stream`; SVG downloads with its own type | yes, or a redirect to the object store |
| Gitea [W12] | by content; HTML as `text/plain`; SVG if turned on | `octet-stream`, `nosniff`, a `sandbox` policy that allows scripts | yes |
| Discourse [W13] | pictures but SVG, PDF, video and audio, by the ending of the file's name | download | yes, or the object store |
| GitHub, raw files (asked for today) | pictures with their type, source as `text/plain` | `nosniff`, `default-src 'none'; style-src 'unsafe-inline'; sandbox` | no: `raw.githubusercontent.com` |
| Jira Cloud ([part 2](#part-2-jira-clouds-attachments)) | not looked at | `attachment`, `nosniff` | no: Atlassian's media address |

- **The plan is stricter than every self-hosted one here:** four kinds of picture, and the whole policy on every file.
- What goes wrong in practice is one way to a file that was forgotten. Gitea had an advisory because one address of
  its API sent HTML as `text/html` with no disposition, while another already had the policy [W14]. One function
  should answer every file.

### Worth settling in the plan

1. **PDFs.** They are downloads, which is the safe choice. If they are ever shown: Gitea found that a PDF does not
   render under `sandbox`, "at least" in Safari, and takes the word out for them [W12].
2. **Every answer about a file needs the headers**, also a part (`206`), and an error whose text repeats the file's
   name.
3. **The name** goes into `filename*` percent-encoded, with a plain `filename` beside it [W15]; no line break or quote
   may pass through.
4. **What is downloaded is still what somebody uploaded.** No header helps against a harmful program under a harmless
   name. GitLab says so to its users in one sentence [W16]; OWASP advises scanning and a separate host [W17].

### Not read or tried

- Safari itself: WebKit's test build is not Safari, and I tried neither its PDF viewer nor iOS. The same goes for
  branded Chrome and Edge.
- Older browsers. Google's page is about "legacy" ones when it speaks of sniffing [W1].
- No page of Mattermost, Slack or Trello that explains its choice in words; Mattermost's is read from its source.
- A search shows only published faults. A new one in a browser is always possible, which is the reason for several
  layers.

## Part 5: where files are kept, and what each way costs

Prices are AWS's published list for us-east-1, before tax, from its price files of 2026-12-01. What a role in AWS
needs is in [part 3](#part-3-s3-from-rust-and-its-own-traps).

### Short answers

1. **The usual shape is the plan's shape:** a folder on the server's disk unless the operator says otherwise, a bucket
   as the choice.
2. **Through the server or by a signed link, the traffic out to people costs the same.** The link saves the server's
   own work, not AWS's bill.
3. **A bucket is outside the backup that the operator already has.** The products say so in their documents, and so
   should ours.
4. **"S3-compatible" is not one thing.** Leaving other stores out of the first version is sound; section 4 says what a
   later one needs.

### 1. What others do

| Product | Without a choice | The bucket | How a reader gets the file |
|---|---|---|---|
| Gitea [K1] | folder (`local`) | S3-like or Azure | through the server; `SERVE_DIRECT` (off) redirects to signed links |
| GitLab [K2][K3] | folder | S3-like, Google, Azure | by link; `proxy_download` (off) sends all through the server. API clients can be allowed to choose |
| Discourse [K4] | folder (from memory, not from these pages) | S3-like | with "secure uploads" on, by signed links |
| Mastodon [K5] | folder | S3-like | straight from the bucket, which is public to read |
| Nextcloud [K6] | folder | S3-like, Azure, Swift | through the server (my reading; the page does not say it outright) |
| Outline [K7] | the operator says which (`FILE_STORAGE=local` is the folder) | S3-like | not read |

- **Changing later is where it hurts.** Nextcloud: setting a bucket on a running instance "will make all existing
  files on the instance inaccessible" [K6]. GitLab has a command that moves them [K3]. The plan needs an answer for an
  operator who changes `--files`: at least a refusal at start when files are recorded that the new place does not
  have.
- **Backup.** GitLab's backup "doesn't back up blobs that aren't stored on the file system" [K8]. Gitea names the
  files as a part of its own to save, whether on disk or in a bucket [K9]. A folder inside the data directory falls
  into whatever copies that directory, and makes it larger.

### 2. Folder against bucket, in money and in risk

| | Folder on the machine's disk | Bucket |
|---|---|---|
| 10 GB for a month | $0.80 (gp3 at $0.08 a GB, AWS's own example price [K10]), and the size is paid whether used or not | $0.23 ($0.023 a GB [K11]) |
| Requests | none | $0.005 per 1,000 writes or listings, $0.0004 per 1,000 reads [K11] |
| When full | the disk that the server's own data is on may fill | no such limit |
| When the machine is lost | gone, unless copied | stays |
| Extra to set up | nothing | bucket, role, lifecycle rule |

- My conclusion: for small teams the money decides nothing either way. The full disk is the folder's real risk, so the
  limits a team and the check for free space matter most there.

### 3. Through the server, or by a signed link

**The bill.** S3 to a machine in the same region is free, and so is data in from the internet [K12]. Out to the
internet is $0.09 a GB from either, after the first 100 GB a month across the account [K11][K13]. So 200 GB a month to
people is $9.00 either way.
- **One trap:** a machine in a private network that reaches S3 through a NAT gateway pays that gateway for each GB. A
  gateway endpoint for S3 has "no additional charge" [K14].

| | Through the server | Signed link |
|---|---|---|
| Who may read is checked | at every read | when the link is made; it then works for whoever has it until it ends |
| Taking a right away | at once | when the link ends |
| The server's work | carries every byte twice, in and out | none |
| Headers of part 4 | all of them | only type, disposition, cache, encoding, language and expiry can be set [K15]; **not** `nosniff` or the policy, though the file then comes from S3's address and not the app's |
| Set up on the bucket | nothing | a CORS rule, when a page's script reads or uploads |
| The app's own policy | unchanged | `img-src` and `connect-src` must name the bucket's address |
| In logs | nothing special | the link is a key: AWS calls such links bearer tokens [S22] |
| Works with the folder | the same code | no, a second way is needed |
| With a role's pass | nothing special | a link ends when the pass does, whatever time was asked for [S22] |

- **For the plan's sizes, through the server is the simpler and the safer one:** one check, one set of headers, the
  same for both places. A link starts to pay when the server's network or processor is the limit. Gitea and GitLab
  show that it can be added later as an option without changing what is stored.

### 4. S3-like stores outside AWS

| What differs | Seen where |
|---|---|
| **No machine's role.** A key is needed, so a secret file | all; Cloudflare R2 can give out short-lived ones [K16] |
| **Address:** an endpoint of its own; some want the path form | GitLab, Nextcloud, Mastodon and Gitea each have both settings [K1][K2][K5][K6]. Backblaze takes both forms [K17] |
| **Region:** its own words | R2: `auto` [K18] |
| **Checksums:** newer ones may be refused | Gitea sets `md5` "for Cloudflare or Backblaze" [K1]; R2 lists the new headers as missing on several calls [K18] |
| **Uploads signed in pieces** (`aws-chunked`) may be refused | GitLab turned it off by default in 17.4 [K2] |
| **Keeping versions** | R2 has none [K18]. Backblaze B2 keeps all versions by default and hides old ones; a rule removes them [K19] |
| **Deleting many at once** | Mastodon has a setting for stores that cannot take 1,000 [K5] |

- **The plan's five plain calls avoid most of it** (my reading): one PUT with its hash in `x-amz-content-sha256`, no
  checksum headers, no signing in pieces, deletes one at a time. What a later version needs is then an endpoint, a
  region as free text, the path form as a switch, and a key read from a file.
- The delete trap of part 3 is worse on B2, where keeping versions is the default.
- Prices, for scale: R2 $0.0185 a GB for new customers from 2027-01-01 ($0.015 until then), traffic out free [K20]. B2
  $6.95 a TB, traffic out free up to three times what is stored [K21].
- **MinIO, the usual one to run oneself, has ended as an open project:** its repository was archived on 2026-04-25,
  "NO LONGER MAINTAINED", and points to a commercial product with a free licence [K22]. Do not name it in our
  documents as the example. SeaweedFS is one that is active; I read only its front page.
- GitLab's sentence fits a page of ours: "Claiming S3 compatibility does not guarantee a provider works correctly"
  [K2].

### Not read or tried

- Garage's page on its S3 support: one address does not resolve, the other asks for a proof that a person is there,
  and I left it.
- Mattermost's page on file storage (404 where I looked). How Outline hands files out.
- The NAT gateway's price a GB: not looked up.
- gp3's price was read from AWS's example ("in a region that charges $0.08"), not from the list for us-east-1.

## Sources

All read 2026-12-30.

| | Page |
| --- | --- |
| T1 | [Atlassian, Trello's object definitions](https://developer.atlassian.com/cloud/trello/guides/rest-api/object-definitions/) |
| T2 | [Atlassian, Trello's REST API: cards](https://developer.atlassian.com/cloud/trello/rest/api-group-cards/), and its OpenAPI file |
| T3 | [Trello's staff, Authenticated access to S3, update (2020-12-09)](https://community.developer.atlassian.com/t/update-authenticated-access-to-s3/43681) |
| T4 | [Atlassian, Adding attachments to cards](https://support.atlassian.com/trello/docs/adding-attachments-to-cards/) |
| T5 | [Atlassian, Nested resources](https://developer.atlassian.com/cloud/trello/guides/rest-api/nested-resources/) |
| T6 | [Trello's staff, Authenticated access to S3 (2020-08-07, replaced in part by T3)](https://community.developer.atlassian.com/t/authenticated-access-to-s3/40647) |
| T7 | [Elsewhere: a developer, on OAuth and Trello (2026-10-20)](https://dev.to/eugeniya_ivanova_4a58eadc/i-chose-modern-oauth-for-trello-then-rolled-back-to-a-key-and-token-3a0g) |
| T8 | [Atlassian, Trello's limits](https://developer.atlassian.com/cloud/trello/guides/rest-api/limits/) |
| T9 | [Atlassian, Trello's webhooks](https://developer.atlassian.com/cloud/trello/guides/rest-api/webhooks/) |
| T10 | [Atlassian, How to format your text in Trello](https://support.atlassian.com/trello/docs/how-to-format-your-text-in-trello/) |
| T11 | [Elsewhere: users, Embed an image in a card (2020)](https://community.atlassian.com/forums/Trello-questions/Embed-Image-In-A-Card-not-as-attachment/qaq-p/1413369) |
| T12 | [Trello, Attachments now scanned for malicious content (2025-04-01)](https://community.atlassian.com/forums/Trello-articles/Attachments-now-scanned-for-malicious-content/ba-p/2987282) |
| J1 | [Atlassian, Add an attachment to an issue](https://support.atlassian.com/jira-software-cloud/docs/add-an-attachment-to-an-issue/) |
| J2 | [Atlassian, Jira's REST API: issue attachments](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issue-attachments/), read in its OpenAPI file |
| J3 | [Atlassian, Configure file attachments](https://support.atlassian.com/jira-cloud-administration/docs/configure-file-attachments/) |
| J4 | [Atlassian, Work item and field limits](https://support.atlassian.com/jira/kb/work-item-field-limits-in-jira-cloud/) |
| J5 | [Atlassian, Jira's webhooks](https://developer.atlassian.com/cloud/jira/platform/webhooks/) |
| J6 | [Elsewhere: developers, on the attachment event (2021)](https://community.developer.atlassian.com/t/how-to-identify-which-issue-is-updated-from-attachment/54324) |
| J7 | [Atlassian, The media node of ADF](https://developer.atlassian.com/cloud/jira/platform/apis/document/nodes/media/) |
| J8 | [Atlassian, bug JRACLOUD-83801 (open)](https://jira.atlassian.com/browse/JRACLOUD-83801) |
| J9 | [Atlassian, request JRACLOUD-96383 (open, 2025-10-13)](https://jira.atlassian.com/browse/JRACLOUD-96383) |
| J10 | [Elsewhere: developers, on media and attachments](https://community.developer.atlassian.com/t/how-to-work-with-attachments-in-comments-media-vs-attachments-nightmare/74338), [a project that does it](https://github.com/Syslifters/sysreptor/pull/713) |
| J11 | [Atlassian, JRACLOUD-97869 (closed as a duplicate)](https://jira.atlassian.com/browse/JRACLOUD-97869) |
| J12 | [Atlassian, ADF's published schema](https://unpkg.com/@atlaskit/adf-schema@latest/dist/json-schema/v1/full.json) |
| J13 | [Atlassian, Malware protection for files (2025-07-01)](https://community.atlassian.com/forums/Trust-Security-articles/Strengthen-protection-for-your-Atlassian-files-with-malware/ba-p/3057134) |
| S1 | [AWS, Signature calculations in the Authorization header](https://docs.aws.amazon.com/AmazonS3/latest/developerguide/sig-v4-header-based-auth.html) |
| S2 | [AWS, Uploading objects](https://docs.aws.amazon.com/AmazonS3/latest/userguide/upload-objects.html) |
| S3 | [AWS, Multipart upload](https://docs.aws.amazon.com/AmazonS3/latest/userguide/mpuoverview.html) |
| S4 | [reqsign-aws-v4 4.1.0](https://crates.io/crates/reqsign-aws-v4), with `reqsign-aws-core` (`src/imds.rs`) and `reqsign-core` (`src/crypto.rs`, `src/context.rs`) |
| S5 | [rusty-s3 0.12.0](https://crates.io/crates/rusty-s3), `src/credentials/serde.rs`, `src/crypto.rs` |
| S6 | [object_store 0.14.3](https://crates.io/crates/object_store), `src/aws/credential.rs` |
| S7 | [aws-creds 0.40.0](https://crates.io/crates/aws-creds), `src/credentials.rs` |
| S8 | [AWS, aws-c-auth's signing test suite](https://github.com/awslabs/aws-c-auth/tree/main/tests/aws-signing-test-suite/v4) |
| S9 | [AWS, S3's error responses](https://docs.aws.amazon.com/AmazonS3/latest/developerguide/ErrorResponses.html) |
| S10 | [AWS, Policy actions for S3](https://docs.aws.amazon.com/AmazonS3/latest/userguide/using-with-s3-policy-actions.html) |
| S11 | [AWS, PutObject](https://docs.aws.amazon.com/AmazonS3/latest/API/API_PutObject.html) |
| S12 | [AWS, DeleteObject](https://docs.aws.amazon.com/AmazonS3/latest/API/API_DeleteObject.html) |
| S13 | [AWS, GetObject](https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetObject.html) |
| S14 | [AWS, Examples of lifecycle rules](https://docs.aws.amazon.com/AmazonS3/latest/userguide/lifecycle-configuration-examples.html) |
| S15 | [AWS, Delete markers](https://docs.aws.amazon.com/AmazonS3/latest/userguide/DeleteMarker.html) |
| S16 | [AWS, Multipart upload limits](https://docs.aws.amazon.com/AmazonS3/latest/userguide/qfacts.html) |
| S17 | [AWS, Conditional writes](https://docs.aws.amazon.com/AmazonS3/latest/userguide/conditional-writes.html) |
| S18 | [AWS, What is Amazon S3](https://docs.aws.amazon.com/AmazonS3/latest/userguide/Welcome.html) |
| S19 | [AWS, ListObjectsV2](https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListObjectsV2.html) |
| S20 | [AWS, Use the instance metadata service](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/configuring-instance-metadata-service.html) |
| S21 | [AWS, Security credentials from instance metadata](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/instance-metadata-security-credentials.html) |
| S22 | [AWS, Presigned URLs](https://docs.aws.amazon.com/AmazonS3/latest/userguide/using-presigned-url.html) |
| S23 | [AWS, HeadBucket](https://docs.aws.amazon.com/AmazonS3/latest/API/API_HeadBucket.html) |
| S24 | [AWS, Instance metadata](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/ec2-instance-metadata.html) |
| S25 | [AWS, Virtual hosting of buckets](https://docs.aws.amazon.com/AmazonS3/latest/userguide/VirtualHosting.html) |
| W1 | [Google, Securely hosting user data in modern web applications (2023)](https://web.dev/articles/securely-hosting-user-data) |
| W2 | [Mozilla, advisory 2025-51](https://www.mozilla.org/en-US/security/advisories/mfsa2025-51/) |
| W3 | [Mozilla, advisory 2024-55](https://www.mozilla.org/en-US/security/advisories/mfsa2024-55/) |
| W4 | [Mozilla, advisory 2025-68](https://www.mozilla.org/en-US/security/advisories/mfsa2025-68/) |
| W5 | [Apple, the security content of Safari 6](https://support.apple.com/en-ug/103354) |
| W6 | [Mozilla, advisory 2022-24](https://www.mozilla.org/en-US/security/advisories/mfsa2022-24/), [bug 1768537](https://bugzilla.mozilla.org/show_bug.cgi?id=1768537) |
| W7 | [Mozilla, advisory 2021-52](https://www.mozilla.org/en-US/security/advisories/mfsa2021-52/) |
| W8 | [Chromium, issue 428283592](https://issues.chromium.org/issues/428283592) |
| W9 | [Elsewhere: V12, on WKWebView (2026-09-15)](https://v12.sh/blog/webkit) |
| W10 | [Mattermost, files.go](https://github.com/mattermost/mattermost/blob/master/server/platform/shared/web/files.go) |
| W11 | [GitLab, content_headers.go](https://gitlab.com/gitlab-org/gitlab/-/blob/master/workhorse/internal/headers/content_headers.go), [send_file_upload.rb](https://gitlab.com/gitlab-org/gitlab/-/blob/master/app/controllers/concerns/send_file_upload.rb) |
| W12 | [Gitea, serve.go](https://github.com/go-gitea/gitea/blob/main/modules/httplib/serve.go) |
| W13 | [Discourse, uploads_controller.rb](https://github.com/discourse/discourse/blob/main/app/controllers/uploads_controller.rb), [file_helper.rb](https://github.com/discourse/discourse/blob/main/lib/file_helper.rb) |
| W14 | [Gitea, advisory GHSA-94rx-fqm6-q23v](https://github.com/go-gitea/gitea/security/advisories/GHSA-94rx-fqm6-q23v) |
| W15 | [MDN, Content-Disposition](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Disposition) |
| W16 | [GitLab, User file uploads](https://docs.gitlab.com/security/user_file_uploads/) |
| W17 | [OWASP, File Upload Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) |
| K1 | [Gitea, Configuration cheat sheet](https://docs.gitea.com/administration/config-cheat-sheet) |
| K2 | [GitLab, Object storage](https://docs.gitlab.com/administration/object_storage/) |
| K3 | [GitLab, Uploads administration](https://docs.gitlab.com/administration/uploads/) |
| K4 | [Discourse, Secure uploads](https://meta.discourse.org/t/secure-uploads/140017), [S3-compatible stores](https://meta.discourse.org/t/configure-an-s3-compatible-object-storage-provider-for-uploads/148916) |
| K5 | [Mastodon, Object storage](https://docs.joinmastodon.org/admin/optional/object-storage/) |
| K6 | [Nextcloud, Primary storage](https://docs.nextcloud.com/server/latest/admin_manual/configuration_files/primary_storage.html) |
| K7 | [Outline, File storage](https://docs.getoutline.com/s/hosting/doc/file-storage-N4M0T6Ypu7) |
| K8 | [GitLab, Back up GitLab](https://docs.gitlab.com/administration/backup_restore/backup_gitlab/) |
| K9 | [Gitea, Backup and restore](https://docs.gitea.com/administration/backup-and-restore) |
| K10 | [AWS, EBS pricing](https://aws.amazon.com/ebs/pricing/) |
| K11 | [AWS, price file of S3](https://pricing.us-east-1.amazonaws.com/offers/v1.0/aws/AmazonS3/current/us-east-1/index.csv), [of data transfer](https://pricing.us-east-1.amazonaws.com/offers/v1.0/aws/AWSDataTransfer/current/us-east-1/index.csv) |
| K12 | [AWS, S3 pricing](https://aws.amazon.com/s3/pricing/) |
| K13 | [AWS, EC2 on-demand pricing](https://aws.amazon.com/ec2/pricing/on-demand/) |
| K14 | [AWS, Gateway endpoints for S3](https://docs.aws.amazon.com/vpc/latest/privatelink/vpc-endpoints-s3.html) |
| K15 | [AWS, GetObject](https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetObject.html) |
| K16 | [Cloudflare, R2's API tokens](https://developers.cloudflare.com/r2/api/tokens/) |
| K17 | [Backblaze, Call the S3-compatible API](https://www.backblaze.com/docs/cloud-storage-call-the-s3-compatible-api) |
| K18 | [Cloudflare, R2's S3 API compatibility](https://developers.cloudflare.com/r2/api/s3/api/) |
| K19 | [Backblaze, Lifecycle rules](https://www.backblaze.com/docs/cloud-storage-lifecycle-rules) |
| K20 | [Cloudflare, R2 pricing](https://developers.cloudflare.com/r2/pricing/) |
| K21 | [Backblaze, B2 pricing](https://www.backblaze.com/cloud-storage/pricing) |
| K22 | [MinIO's repository](https://github.com/minio/minio) |
