# Releasing: from finished work to a customer's install

A change passes five stages (work item 746, ADRs 0114 and 0122). A session takes it through each by the command named here, and
stops only where the owner's word is needed.

| Stage | What moves it on | Which session | Checked first | On the board | The owner's word |
| --- | --- | --- | --- | --- | --- |
| **On `master`** | `make push message="<n>: …"` | the work item's | the gates and a review ([conventions.md](conventions.md), "Starting and finishing a work item"); `ci.yml` green afterwards | Done, then `brigade work-item release <n> Brigade <version>` | only for what "Agree" names there |
| **On development** | nothing: it takes each green commit by itself | the one that pushed | `/build` names the commit | nothing | no |
| **In a release** | `make release version=<v> work_item=<n>` | the one whose work item the cut is; the others hold their pushes | development runs that commit; the changelog's section and its "Who must act"; each harness's status ([Cut a release](../../developer/release/cut-a-release.md)). Afterwards, before anybody else pushes: `scripts/release-stored.sh <v>`, which keeps what the released server leaves on a disk | the next release added, this one published, its notes brought there by `scripts/release-board-notes.sh <v>` | no: the advisor's session decides ("What stands on the owner's word", below) |
| **On production** | `scripts/server-update.sh update <v> <place> <decision>` | one on the operator's machine, which has the target file | `scripts/server-update.sh check <v>`: the release is out, and what it says of going back ([Update it with the script](../../project-owner/server/keep-the-server.md#update-it-with-the-script)) | a comment on the release's work item | each update |
| **At a customer** | they update themselves: the release's page, its "Who must act" lines, the weekly email, and the update pages for [members](../../team-member/update/README.md) and [operators](../../project-owner/server/keep-the-server.md#update-it) | none; a customer who asks is answered through the advisor's session | what they run, as they read it from `brigade whoami` or from the app | nothing | no: the advisor's session writes |

What a customer runs is kept in the operator's own notes, never in the repository or on the board.

## When a stage fails

| Stage | What is so | What the session does |
| --- | --- | --- |
| `ci.yml` red | nobody pushes on top of it, and nothing is released | whoever pushed mends it |
| `deploy-development.yml` red | "The development server", below, says what each colour means | whoever pushed mends it |
| a release stopped halfway | its number may be spent, and its tag stays for good | [Recovery](../../developer/release/cut-a-release.md#recovery) says for each place where it stopped how it goes on |
| production did not come up | the script went back by itself, and says which version answers, or that none does | reads what the script printed, tells the owner, and tries that version no second time without a cause found |
| production has to go back later | `scripts/server-update.sh back <v>` keeps what was written since, and works on a server that is down too; with `with-copy` what was written since is no longer served | asks the owner first, in both cases |
| a customer's server is behind | [any order works](../../project-owner/server/keep-the-server.md#a-server-and-plugins-of-different-versions) from server 0.11.0 on | gives them the "Who must act" lines of each release between |

## What stands on the owner's word

Four steps (decision `746 c41774c2`), each of these every time, as a decision on the board that names it,
which may be given ahead: an update of production, or going back there; `release_over_ci`; a deploy to a
hosted Supabase project; moving the oldest server that we promise to work with (decision `Brigade 33584a47`).

Two more were on that list until 2026-12-29, and are the advisor's session's now, the one that leads the others (decisions `Brigade 6a6268bd` and
`Brigade 5584e0eb`, ADR 0122): when a release is cut, and writing to people, a customer by name included. Every other session cuts a release on its word, and writes to
people outside only through it. Where no session leads, a release waits for the owner's yes, and so does writing to a customer by name.

Everything else in the table a session does alone. For production the script takes one of three
questions, word for word, "Update production to 0.74.0?", "Go back to 0.19.0 on production?" or "Go back to 0.19.0 on
production, with the copy?", with the option "Yes" and no more in it. One decision serves once: a try for which the
server was stopped uses it up, one that was refused before does not. A yes with a condition, such as a day, is no yes
to the script: when the condition holds, ask again.

## The rules of each stage

- **The development server** is `https://development-brigade.appshapes.com` (the owner's decision `Brigade 92886a95`
  of 2026-12-29, work item 737, ADRs 0111 and 0113), Brigade's one environment that is not production. It runs the
  newest commit of `master` that `ci.yml` is green on, with no step by a person; `/build` there says which. A red
  `deploy-development.yml` means that this commit's server does not build, or did not answer there and the one before
  runs again: whoever pushed it mends it. A warning on a green run is the registry or the instance, and is looked at
  by whoever sees it. It has made-up teams alone and no real person but who signs in to test it, never the team's
  board, a copy of production's data or one of its secrets, and everything on it may be deleted at any time. Real
  people have a place on it all the same: a session that is about to start it empty first tells the owner, or the
  session that leads for them, and waits for no answer. **Production**, `https://brigade.appshapes.com`, runs
  releases. The page is [The development server](../../developer/build-and-test/development-server.md).
- **The board's releases are kept ahead** (the owner's word of 2026-12-27, decision `d1e1e307` on the project Brigade,
  work item 694, ADR 0095), so that the project's page says which release comes next and what it carries. A release
  carries the plugin, the server and the app under one number (ADR 0110), so the project has one line of releases,
  with no name; its lines `plugin` and `server` ended at 0.73.0 and 0.19.0. The next release is on the board before it
  is cut.
  - **A landing** puts its work item into the release that carries it, once it is in Done and not before: `brigade
    work-item release <number> Brigade <version>`. The version is the first whose tag has the work, so a tagged
    release that is not yet out on the board takes nothing that landed after its tag. When the release that carries it
    is out already, `brigade release carried Brigade <version> <number>` says so. Work of which a part waits on
    another repository's release goes into that one as well, which keeps it on the lists until then.
  - **Into none** goes a work item that ships nothing, and a session puts no unfinished one into a release. What the
    owner planned for one stays in it.
  - **A cut** adds the next release as soon as its tag is out (`brigade release add Brigade <next>`), under the next
    minor version unless the work on `master` says otherwise. Once its own release is published, it says so on the
    board (`brigade release publish Brigade <version>`), which takes the finished work it carried off the lists, and leaves
    `scripts/release-board-notes.sh <version>` running, which brings its notes there once they are written (ADR 0116). A cut
    that takes another number than the board has first renames the release to come (`brigade release rename Brigade
    <its number> <version>`), unless that number has a tag.
  - **What a release does not take off the lists is closed by hand** at the cut: a work item in Done whose landing
    comment says that nothing ships, and a roadmap item of the project Brigade when every work item under it has
    ended.

  `make release` prints the step at its end and runs none of it; the commands, their order and what to do when one is
  refused are in [Cut a release](../../developer/release/cut-a-release.md), "Write the release on the board". A
  pre-release writes nothing there, and the standing work items 434 to 436 are closed already.
- **A release stands on a green run** (work item 399, ADR 0015; the owner's ruling of 2026-11-22). `make release`
  reads `ci.yml`'s run with `scripts/release-ci-check.sh` and prints what it is: on the commit it starts from, before
  anything is changed, and on the release commit, between its push and the tag. A run in progress is waited for, in
  every case. Over a red run, or none, they stop. `release_over_ci=<the red run's id>` on the command line, or
  `release_over_ci=missing:<the commit's sha>`, releases anyway: that variable is the owner's to allow, and a session
  passes it only on his word, given for that run or that commit. Never tag a release by hand past the check: run
  `scripts/release-ci-check.sh "$(git rev-parse HEAD)"` first. After a stop with the release commit already pushed,
  the same `make release` again goes on from the check, once the run is green or with the override. `release.yml` asks
  again before it builds or publishes (work item 416, ADR 0028): `scripts/ci/release-guard.sh` holds that the tag's
  commit is on `master` and that `ci.yml` is green on it. The override reaches it in the tag's message, where the
  script writes the `release_over_ci` it was given as a line of its own, and nowhere else: never write that line by
  hand. A tag pushed by hand over a red or a missing run, or on a commit `master` does not hold, publishes nothing,
  and its tag stays, because the ruleset `protect-release-tags` lets a release tag be neither changed nor deleted: the
  release then takes the next version. Change the guard only just after a release, never just before one: a fault in
  it stops the next tag's workflow, with the tag public.
