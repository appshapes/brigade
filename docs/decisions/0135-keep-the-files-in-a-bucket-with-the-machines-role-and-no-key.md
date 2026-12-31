# 0135. Keep the files in a bucket with the machine's role and no key

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none
- **Corrected:** 2026-12-31: the Decision says, from others' reports, that S3 answers "not allowed" where there is nothing to a role that may list the names under its prefix alone. Measured at AWS on that day, with a short-lived role that had exactly the rights of the operator's page: for a name under the prefix that is not there S3 answers 404 to a GET and to a HEAD, and 403 for a name outside it and for a listing of the whole bucket. The decision stands: the server takes 404 for absent, and still asks the listing where it is answered 403.

## Context

From work item 782 on a server keeps the files of its teams' work items in a folder on its own disk (ADR 0132). The owner decided that the operator says where they are kept, and named an S3 bucket among the choices (decision `780 ebf94211`). A server on a small machine at AWS has a disk of 20 GB, and a team may have 5 GB of files.

The server links few modules, each one named in `server/deny.toml`. The official SDK for S3 would bring 94 packages with it, and the smallest crate that signs a request and reads a machine's role 17 ([the research for 780](../research/work-item-files.md#part-3-s3-from-rust-and-its-own-traps)).

A bucket differs from a folder in three ways that matter here. A lock on it does not keep a second server out. One that keeps versions does not delete the bytes of what is deleted. And no copy of the data directory has it.

## Decision

- **`--files s3://<bucket>/<prefix>` keeps every whole file in the bucket, and the server still passes all bytes itself.** Who may open a file is asked as before, no bucket is public, and nobody is given an address of S3's.
- **The machine's role is the only way in.** The server asks the instance for the role's pass, with the token that AWS wants first, and signs each request itself with `ring`. There is no option for a key, and no new crate. `169.254.169.254` is the one address besides this machine's own that is asked over plain HTTP, by the client for the bucket alone.
- **The bucket has all that must not be lost or be older than the files**: which files a team has, how many nights each had no work item, and when the last night was. A copy of the data directory that is put back brings no old count with it, for which a file could be deleted too early.
- **What comes stays on the server's disk**, in `file-state/` in the data directory: the pieces of an upload, and of the files those that were asked for last, up to 1 GB and as long as the disk has room. A file for which it has none is not opened. All of that can be lost.
- **A server that had files in the bucket starts without S3.** Messages and boards do not wait for it. Until S3 answers, no file can be opened or added, and none is deleted. The same holds when S3 refuses the role, or answers a part of the calls alone. A start waits a few seconds for S3 and no longer; a first start needs it. Once a call had no answer, nothing is asked for ten seconds, so that one person waits and not each picture of a page. One team has at most half of the places for work with files.
- **The role may list the names under its prefix alone, and the server gets by with that.** To such a role S3 answers "not allowed" where there is nothing. The server then asks the listing for that one name, and takes it for absent only when the listing says so. We have not measured this at AWS: we know it from others' reports, and the stand-in does the same.
- **A file is written once and under its own hash.** S3 refuses it when its bytes are not those of the hash, or when something has its name.
- **A file is deleted by its version.** Where the role may not do that, it is hidden, and the log and `--check-files` say that its bytes stay.
- **The last server that started on a prefix is the one that deletes there.** Each start writes who it is into the bucket, and before a night deletes anything the server reads that it is still the last. One that started without S3 looks, once S3 answers, whether the files there are its own and whether another server started later, and writes it then. One that is not deletes nothing and says so in its log.
- **`--check-files` tries a place, and `--move-files` takes the files to another one** while the server is stopped. The new place gets its mark last, so a server does not start on half of the files. Nothing is deleted in the old one. When the files go back to a place that they were in before, what was deleted meanwhile is there still, and goes in the first night unless a work item has it.

## Alternatives considered

- **A key in a file, for S3 and for what is like it at other companies.** A second secret for the operator to keep and to renew. It can be added beside the role when somebody needs it.
- **The official SDK, or `reqsign-aws-v4`.** They would save the signature and the pass, 200 lines that AWS's own examples hold. The listing, the tries and the refusals would still be ours to write.
- **A list of the files on the server's disk.** It would save one listing for each team at a start, and be wrong after every loss of the disk.
- **Links to S3 that the browser follows.** At AWS they cost the same, and ADR 0132 says why a link that works for whoever has it is not wanted.
- **A server that refuses to start on a prefix that another used.** It would stop whoever puts a server on a new machine, on the day that they can use it least.
- **Leaving the versions to a rule of the bucket.** Then a file that was removed is there for 30 days and the rule's, and what the security page says depends on a setting that the server cannot see.

## Evidence

- The signature gives the four signatures of S3's own examples and the one of AWS's test suite that has a role's token (`bucket/sign.rs`).
- A stand-in that keeps versions, lets a pass end, stumbles, refuses single rights and loses an answer holds the rest (`bucket/standin.rs`, `store.rs`): a new disk, a second server, a move that breaks off, a role that may not delete a version.
- What was tried in a real bucket is on work item 784.

## Consequences

An operator with a bucket has a second thing to give rights on and to keep a copy of, and the server's disk stays small. Without S3 no file can be opened that is not at hand, and none is added; the board goes on. A large file that is not at hand begins to arrive once the server has all of it.

Whoever may read the bucket in the operator's AWS account can read every file. A copy of a data directory that is started somewhere with the same role would take the prefix over: it is started with `--files off`. `--remove-team` knows a copy by its host name, its path and the server's last start; a copy made since that start, under the same name and path, it takes for the server.

We look at this again when somebody wants a store that is not at AWS.

## References

Work item 784 of roadmap item 780; decision `780 ebf94211`; ADR 0132; the plan, [`.context/plans/files-on-work-items.md`](../../.context/plans/files-on-work-items.md), sections 3 and 12; [Run the server](../project-owner/server/run-the-server.md#files-in-an-s3-bucket).
