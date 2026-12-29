# Work from the Brigade Board

Brigade's own work is on the Brigade Board of the team `appshapes`, on the Brigade server at
`https://brigade.appshapes.com`: on a board since 2026-11-11, on this team and server since 2026-11-13. Six
repositories are on the team (brigade, cavalry, muster, telder, appshapes-www and tally) and share one board
and one number sequence. A work item's number is the commit prefix ([Commit and push](commits.md)).

## What you need

The Brigade plugin, this machine joined to the team, and, as long as the team's server is older than 0.11.0,
`syncthing` on `PATH`, because file sync carries the board until then ([Install](../../team-member/install/README.md), [Join](../../team-member/join/README.md)). A session started
in the checkout then has the board.

## Read, add and change a work item

The board is the product's own, so this repository has no skill of its own for it. A session runs one `brigade
work-item` command for each of these, asked for in words or with the plugin's skill
([Keep the team's work on the Brigade Board](../../team-member/use/work-items.md) has every verb and refusal):

| To | Command | Plugin skill |
| --- | --- | --- |
| see the board | `brigade work-item list`; `--all` adds the hidden Hibernating list | `/brigade:work-items` |
| read one | `brigade work-item show <n>` | `/brigade:work-item <n>` |
| add one | `brigade work-item add --tag brigade`, with the title, a blank line and the description on stdin | `/brigade:work-item add <title>` |
| take one | `brigade work-item assign <n> --mine`, then `brigade work-item move <n> doing` | `/brigade:work-item <n> assign me`, then `<n> move doing` |
| comment on one | `brigade work-item comment <n>`, with the text on stdin | `/brigade:work-item <n> comment <text>` |
| move one to Done | `brigade work-item move <n> done` | `/brigade:work-item <n> move done` |

- The lists are Hibernating, Wanting, Doing and Done. A new work item goes to Wanting, and the board gives it
  the next number.
- Never put a secret, a credential, a recipient's address or a customer's name on a work item: the board is a
  folder on every teammate's machine.
- A comment carries no `Session stamp:` line: the board records the member and the session of every change.
- A `card N` in a commit, a comment or a plan is a Trello card of the time before the board. The Brigade cards
  that were open on 2026-11-11 are work items with the same numbers.

## Start a work item

`/brigade:work-item-start <number> [<session>…]`, the plugin's skill from 0.54.0 on (in another harness, its
Brigade package's skill of that name; on an older plugin, `/brigade:update` first), takes one from reading it to
Done on its own, asking you only where the work item leaves a real choice. Its steps follow this repository's rules, which govern them where they say more
([Conventions](../../agent/repository/conventions.md)): the work item read, assigned to you and moved to Doing,
the session named after it, the scope and approach agreed with you, the work built under the rule files and
proven against each done criterion (a green build alone proves nothing), an agent review, the push to `master`
with `ci.yml` and then `deploy-development.yml` watched to green (the [development server](../build-and-test/development-server.md)
then runs it; a release is not part of it), the
work item's scratch removed from `.ignored/`, the landing comment on the work item, and the work item moved to Done. Further arguments name other sessions of yours
that this one leads over Brigade.

## When a work item is finished

Its done criteria are met, the work is on `master` with `ci.yml` green (a research or decision work item: its
answer is on it), and nothing on it is open. Then remove its scratch from `.ignored/`, moving out first what has
to outlast it, write the landing comment (where the work landed, what changed, how each done criterion was checked,
what of its scratch was kept, what is still open and whose it is) and move the work item to Done, without
being asked. Then put it into the release that is to carry it, `brigade work-item release <n> Brigade '<line> <version>'`,
the line being `plugin` or `server`; `brigade release Brigade` shows the one to come of each, with `no` under OUT, and of
two the later one, because the earlier has its tag. Work that ships nothing goes into none. When something is still open, say what it is and leave the work item where it is;
never report one as finished without having moved it. Done is not closed: the release takes the work item off the
board's lists once whoever cut it has published it there
([Write the release on the board](../release/cut-a-release.md#write-the-release-on-the-board)). Outside a release,
closing is the owner's.

## A typical cycle

```
1.  /brigade:work-item-start 265      read, take, agree the scope, build, prove, review, push, CI, clear the scratch, comment, Done
```

The same by hand:

```
1.  brigade work-item show 265        read it (or add one with brigade work-item add --tag brigade)
2.  brigade work-item assign 265 --mine
3.  brigade work-item move 265 doing
4.  work, in conversation             plans in .context/plans/, scratch in .ignored/265/, make test
5.  /commit 265                       commit and push to master, then watch ci.yml until it is green
6.  rm -rf <checkout>/.ignored/265    its scratch, by its absolute path, once what has to last is moved out
7.  brigade work-item comment 265     the landing comment, on stdin
8.  brigade work-item move 265 done   when every criterion is met and nothing is open
9.  brigade work-item release 265 Brigade 'plugin 0.71.0'   the release to come that carries it, unless nothing ships
```
