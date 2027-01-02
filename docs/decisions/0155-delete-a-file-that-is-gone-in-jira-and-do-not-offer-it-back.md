# 0155. Delete a file that is gone in Jira, and do not offer it back

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none
- **Corrected:** 2027-01-02: the Context said that a file is missing from Jira's list wherever Brigade's account may not read the comment. That holds for a file that was put into the comment itself. The ADR says now what Jira does with one that the comment only names, and has the four files of the try.

## Context

The files of a team's Trello board come onto the work items here (ADR 0133). One that is taken off its card there is removed here too, and anybody in the team can put it back for 30 days. The files of a space in Jira are to come in the same way (work item 840).

Jira has a thing that Trello does not: a comment can be for some people only, and so can the file that hangs on it. Jira does not tell Brigade which files those are. Where Brigade's account may not read the comment, a file that was put into the comment itself is missing from the list. One that was on the issue first, and that such a comment only names, is in the list like any other. Where the account may read the comment, the file is in the list with no mark, and only the text of the comment names it.

So when a file that is here is no longer in the list, either somebody deleted it, or its comment is for some people now. Jira's answer is the same for both.

## Decision

- **A file of Jira that is not for everybody any more, or is not there any more, is removed here and cannot be put back.** The server deletes its bytes at once. The board marks the file as gone for good, and its history says "deleted a file, or let only some read it", without the file's name, also in the lines from before.
- **The files of a work item go in the same way when it is deleted in Jira, gets a security level, or cannot be read there any more.** Its texts stay. One that was moved to another space keeps its files, because they are there still.
- **The files of finished work that has left the board's lists stay as they are**, also when Jira deletes or restricts them later. Such work is not read again, as for its comments, and a page says so. The files of a card that is archived at Trello stay in the same way.
- **Nothing goes while the team has files off or the space is paused.**
- **Only files that came from Jira are treated so, and only a change of Jira's can say it.** A file of Trello, and one that somebody added here, can be put back for 30 days as before, whatever somebody writes by hand.
- **One that everybody may read again comes again, as a new file.** One that somebody had removed here does not.
- **Which file is for some only is found by its name, in whatever form it stands in such a comment.** Where two files have that name, both stay in Jira. While such a comment cannot be read, nothing is said of any file of that work item: none comes and none goes.
- **A file comes once it is a minute old by Jira's own clock**, because Jira has the file a moment before it has the comment that names it.
- **A file comes when a person with an active account attached it.** The app says how many stay there, by the reason, and never names one that only some may read.

## Alternatives considered

- **Put back for 30 days, as from Trello.** Anybody in the team could open again what somebody in Jira had just closed to them.
- **Keep the bytes and show "somebody has to ask".** Somebody would have to know which of the two it was, and nobody here can.
- **Bring no file of a work item that has a comment for some.** It is the simplest rule, and it would keep most files of a service team in Jira.
- **Bring the file and take it away when the comment turns out to be for some.** It would have been open to the whole team meanwhile.
- **Follow the files of finished work too.** Every finished issue and its comments would be read again and again, for every space.
- **Take the files off work once it is finished.** The promise would hold strictly, and finished work would have no files here.

## Evidence

- At a real site of Jira on 2026-12-31, on a made-up space: what the list of files and the comments answer for a file on a comment for some, with an account that may read it and with one that may not ([`.context/plans/jira-sync.md`](../../.context/plans/jira-sync.md), section 12).
- The same site on 2027-01-01, against the development server, with Brigade's account as a plain viewer of the space:

  | How the file got to the comment | Who may read the comment | Jira's list for Brigade's account |
  | --- | --- | --- |
  | It was attached to the issue by itself, and a comment made a second later names it | administrators | has it, so it came |
  | It was put into the comment, which was limited 5 s later | administrators | does not have it |
  | The same, and the comment was limited after the file had come | administrators | had it, then did not: it was gone here within a minute |
  | It was put into the comment, which was limited 5 s later | viewers, Brigade's account among them | has it, and the rule on the name kept it out |

  That Jira shows a file which a comment only names rests on one try, and that it hides one which was put into the comment rests on two, and on the try of the day before.
- Tests against a stand-in hold both ways in which a file can be gone, that nobody can put it back, that its bytes are deleted, and that nothing goes while a comment cannot be read (`brigade-server/src/app/follower/tests/jira.rs`, `brigade-connect/src/jira/files.rs`). The Go side and the server read the mark alike (`files-gone-for-good.json`).

## Consequences

Whoever deletes a file in Jira by mistake cannot get it back from here. Somebody in the team can have opened it before, and has a copy then. The file's name stays in the board's files on every member's machine, where a plugin from before this change still shows it, and the operator's copies of the server keep the file for as long as they are kept.

A change that somebody writes by hand can pass for one of Jira's, and mark a file of Jira's as gone for good. Every member can take a file off a work item already; what is new is that nobody can put it back. While the file is open to everybody in Jira and its work is on the board's lists, it comes again by itself as a new file. It does not where the change had removed it first, or where the work is finished and has left the lists. The original is in Jira in any case. The server keeps the bytes while another work item names the file's id, so a change by hand can also keep a file open here that is gone in Jira.

A file of finished work can be open here to the whole team after Jira has closed it to some. Whoever wants it gone removes it here too.

A name that stands by chance in a comment for some keeps its file in Jira, and the page counts it with the others.

We look at this again if Jira begins to say of a file who may read it.

## References

Work item 840 of roadmap item 754, with the leader's decisions of 2027-01-01 on it, the owner's on finished work (`a8da1c90`), and the owner's that no file of Jira is put back and that the risk of a change written by hand is accepted (`bc0ac0ed`); [Security, section 23](../security.md#23-the-board-in-a-browser); [A space from Jira](../team-admin/configure/features-in-trial.md#its-files).
