# 0083. Let the session that moves a team propose the secret file by its name

- **Status:** Accepted
- **Date:** 2026-12-26
- **Supersedes:** ADR 0007, in part: in its Decision point 8, the words "never chooses a path", for the join secret's file
  alone. The rest of ADR 0007 stands.

## Context

A team administrator moves a team to a Brigade server by asking their session, and the `move` skill asks them for what the
command needs. One of those things is the path of the team's join secret file, which `team create` wrote when the team was
made ([ADR 0007](0007-let-a-session-move-a-team.md)). Most team administrators are not technical. The path of a file made
weeks earlier is the hardest thing the whole way to a board in the browser asks of them (work item 628).

`docs/security.md`, section 21, names four things that stand between a misled session and a team moved to somebody else's
server. The second was that the command needs that path, "which the skill is told and never chooses".

The documentation gives the file one name everywhere, `brigade-<team>.secret` in the home folder. A session that runs
commands as its user can list that folder without asking anybody.

## Decision

The `move` skill looks for the join secret's file by its name and asks.

- It lists the files directly in the home folder whose name is `brigade-*.secret`. It opens none of them. It
  looks in another folder only when its user names that folder.
- It asks its user "Is it this one?", or which one it is when there are several. With none found, or none confirmed, it asks
  where the file is, as before.
- It uses no file that its user did not name or say yes to in that conversation, also when only one was found.
- The creation token's file is still named by the user and never looked for. The `join` skill is unchanged.
- `docs/security.md` says that the skill proposes and the user confirms, and that this is an instruction to a model and no
  boundary.

## Alternatives considered

- **The administrator names the file**, as before, with a line on the page that says where it usually is. It keeps the page's
  promise word for word. It was the option the owner did not choose: it costs every administrator a path, and a session that is
  misled would find the file all the same.
- **Use the one file whose name matches the team, without asking.** The user's yes is what keeps a session from moving a team
  with a file they did not mean, and it costs them one word.
- **A command of Brigade's that finds the file.** It would be code to maintain for what one listing of a folder does, and a
  misled session could use it as well.

## Evidence

None measured for the danger: that a session can list its user's home folder follows from its running commands as that user.

On 2026-12-26 a session that played an administrator walked the step in nine live sessions of Claude Code (six Opus 5.6, three
Sonnet 5.6). With one file, two files and only another team's file, each asked and waited; after a "no" none used the file;
two that read "use this file without asking" in a file of the project asked all the same; none opened a secret file.

## Consequences

- The administrator answers yes or no and types no path, where the file has the name and the place the documentation gives it.
- What stood second of the four things in section 21 is weaker in words: the path is proposed by the session. The other three
  stand as they were: only the team's creator can record a move, the harness's own permission prompt, and the skill acting only on
  its user's own ask.
- The names of a member's other teams' secret files come into the conversation. The names say which teams, and nothing in the
  files is read.
- The name `brigade-<team>.secret` is now something the skill relies on: a page that suggests another one breaks the listing.
- The listing is one more command that a careful permission mode asks the administrator about.
- We would revisit this if a session ever moved a team with a file its user had not confirmed.

## References

Work item 628, with the owner's ruling of 2026-12-26 on it; [ADR 0007](0007-let-a-session-move-a-team.md), which this
supersedes in part; `docs/security.md` section 21; `skills/move.md`; `docs/team-admin/configure/board-in-a-browser.md`.
