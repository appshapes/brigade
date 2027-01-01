# 0142. Keep a whole key, lines and a release's origin on the board

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

The board can say of a work item which card of another tool it is (work item 757). That was made for Trello, whose cards have a number and a few extras, and which has no releases. Jira, which comes next (roadmap item 754), has three things that Trello has not. People call its work by a whole key, such as `FERRY-41`, and say that in a meeting and in a commit. Its work items have fields that we have no place for, such as a priority, a reporter and links between them. And it has releases: a version or an epic, which somebody can take back after it was out.

The board's files are read by every plugin and every server of a team, which are updated at different times. So whatever is added has to be something that an older one can leave out without saying anything untrue that matters.

## Decision

Four optional fields and a word are added to the board's files, and one meaning to a field that is there. The server alone writes them: no command, no act of the app and no person does.

- **`elsewhere.key`: the whole key.** In the app it stands wherever our number would, and finds the work item as the number does. A session reads it in the work item itself; its listings keep the number, which stays and is what a command takes.
- **`elsewhere.added.lines`: what the tool has a field of its own for,** each with the name of the field and a text, or with the key and the link of another work item there. They stand as a small table under the description and are no part of it. At most 50 stand there. The line `Resolution` is the tool's own word for how something ended, and stands with how the work item stands there.
- **`elsewhere.stands: "done"`: it is done there.** A card on Trello is only open, archived or gone; work on Jira ends.
- **`elsewhere.gone`: which way a card went that was not deleted.** Jira can show a card to some people alone from one day on (`for some`), or it cannot be read any more and Jira does not say why (`unreadable`). Both stand as `deleted`, which every reader knows, and `gone` says which of the two it is. It is empty again once the card can be read.
- **`release.elsewhere`: which version or which epic a release is,** with its key, its link, and its whole name where that is longer than a name here can be.
- **A release can be "not out after all".** That is an empty day in `published`, which every reader since 0.66.0 takes for "not out". What it had carried stays written, and is what the app counts as back in the list for finished work. No command writes it, because here nobody takes a release back.

Whether a project says "Comes out next" does not hang on another tool: it is there for each project with a release that is not out. Epics have no order, so none of several is called the next one.

## Alternatives considered

- **Two more words in `stands`** for the two ways in which a card goes. Lost: every reader takes a word there that it does not know for `open`, so an older one would show a card that just went as open, and say in the history that it is open again.
- **Put the key into the title.** Lost: it would go back to Jira in the title, and each rename there would meet it.
- **Let the key take the number's place.** Lost: commands, commits and links of the team hang on the number, and two projects of Jira have the same ones.
- **A field for each thing that Jira has.** Lost: each would be a change to both readers, and a team's own fields can never have one.
- **Write the lines into the description.** Lost: whoever edits the description would change what is Jira's, and it would go back as text.
- **Drop a release that was taken back, and make a new one.** Lost: the work in it, its notes and what was said to hold since it would hang on the old one.

## Evidence

Both readers give one answer to four new boards, which are written by hand in `internal/harness/workitem/testdata/boards` (`elsewhere-lines`, `elsewhere-gone`, `releases-elsewhere`, `changed-not-out`). The end-to-end test `TestWorkFromAnotherToolReachesBothMachines` brings a work item with a key and an epic through the server of this change, and, with `scripts/ci/versions-apart.sh`, through the released one and the oldest that is promised to work.

What an older reader makes of `gone` was tried on 2027-01-01. The program that writes the boards' answers, `cmd/brigade-board-cases`, was run from the source of the tags `v0.77.0` and `v0.74.0` on the files of `elsewhere-gone`. These are the rules of the released plugins and not their built binaries. Of five cards it wrote:

| Card | This change | 0.77.0 | 0.74.0 |
| --- | --- | --- | --- |
| 41 | `is shown only to some people in Jira`, then `comes from Jira again`; stands `open` | `deleted on Jira`, then `is open again on Jira`; stands `open` | nothing of Jira |
| 42 | `cannot be read in Jira any more`, then `deleted in Jira`; stands `deleted` | `deleted on Jira`; stands `deleted` | nothing of Jira |
| 43 | `cannot be read in Jira any more`, then `is shown only to some people in Jira`; stands `deleted`, `gone` is `for some` | `deleted on Jira`; stands `deleted` | nothing of Jira |
| 44 | `deleted in Jira`; stands `deleted` | `deleted on Jira`; stands `deleted` | nothing of Jira |
| 45 | `archived in Jira`, then `is shown only to some people in Jira`; stands `deleted`, `gone` is `for some` | `archived on Jira`, then `deleted on Jira`; stands `deleted` | nothing of Jira |

Both read the five work items and the three lists of that board.

## Consequences

- An older plugin or app shows the number without the key, no lines, and a release without what it is there. It takes `done` there for open. That is harmless only as long as the server also ends the work item here whenever it ends there, which the Jira sync has to do in the same change.
- An older plugin or app says `deleted` of a card that only some people see now, or that cannot be read, where a newer one says which it is. That is not exact, and right in what counts: the card is no longer there for the board, and work that somebody here did on it goes on.
- Whoever brings in another tool has a place for its keys, fields and releases, and adds nothing to the files for that.
- An ordinary team's releases fit. What is left out, and looked at again when somebody needs it: a release that is a version and an epic at once, a work item with more than 50 such lines, of which the first 50 stand, and the whole name of a release that is longer than 1,000 characters.
- A tool's text in a line or a name is an outsider's: it is cleaned as a title is, and a session reads it as something that was said there.

## References

Work item 832, and 817 for the plan (`.context/plans/`). The readers are `internal/harness/workitem/elsewhere.go` and `releases.go`, and `server/crates/brigade-board/src/elsewhere.rs` and `releases.rs`. ADR 0112 says which servers are promised to work.
