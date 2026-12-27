# 0087. Let a comment be for somebody, and stand on their Home until they put it away

- **Status:** Accepted; superseded in part by 0088
- **Date:** 2026-12-27
- **Supersedes:** none

## Context

Home showed a person the last comment on their own work items until they opened the work item. A comment on anybody else's work item
reached nobody: a session that had something to say to one person wrote it on the board and then sent a message beside it, or did not
say it. What was opened was gone, whether or not anything had been done about it. Work item 639 asks for a comment that
names whom it is for.

Two things on the board name a person already: a question (`brigade decision --to`, ADR 0071), which wants an answer that is written down,
and a wait on a member, which holds a work item up. A comment for somebody is neither.

## Decision

- A comment may say whom it is for: one member of the team, the writer too. It is said with `brigade work-item comment <number> --for`
  and with `For…` at the box of the board's app. It is a comment like any other to everybody else, and the whole team can read it.
- It stands on that person's Home, whoever has the work item, until they put it away or answer. Opening the work item takes its mark of
  being new and nothing else.
- A comment that they write on the work item in the app with their own hand is an answer. A session's comment is one only with `--answers`, which its skill allows
  when its user has answered in words. A note of the writer's own goes only by being put away or by `--answers`.
- An answer names the notes that it answers: those that its writer's page showed them when they wrote it, or that stood on the board of their session's machine. A note
  that reaches the board late, from a machine that was offline, is thus not answered by what was said without it, and neither is one that came while the
  writer's browser was offline. A decision answers no note.
- That a comment is for somebody, and that it was answered, are in the board's change files, so every machine folds them alike. Each such comment is named by
  its work item and the version of its change. An older Brigade leaves both members out of what it shows and keeps them in the files.
- That it was put away is the person's own: the server keeps it beside their stars (ADR 0078), so it is away in every browser, and the board does not
  have it. It keeps the last 2,000 of a person in a team.
- That it was opened is kept by the browser, as for every comment.
- Written by a session, it goes out the way a question does: to Slack or mail where the person subscribed, else to a session of theirs,
  by the label that was given and by every label of theirs, those of somebody who was joined into them too. The
  command says which, or that nobody was told. Written in the app it is sent nowhere, and the box says so before it is sent.
- The command refuses the eleventh in a day for one person.

It is no notification. A notification is a second thing beside what it is about, with a list, a count and a state of its own to clear. Here
there is one thing, the comment, in the one place that already says what waits for a person.

## Alternatives considered

- **A list of notifications, with a bell.** Lost: a second place to look at, which fills with what nobody chose to say to that person.
- **Every `@name` in a comment's words.** Lost: the words of a comment are free text that sessions write by the hundred, a name in them is mostly
  a mention, and a renamed member would be missed. The one field says one person.
- **Gone when it is opened, as other comments are.** Lost: whoever opens one on the way to something else would lose it.
- **"Put away" as a change of the board.** Lost: every machine of the team would hold when each person dismissed what, and the sender
  would read it as an answer.
- **"Put away" in the browser alone.** Lost: a person with two machines would put each away twice.
- **Whatever the person writes after it as an answer, by the order of the files.** The first build did so. Lost: a note that was written offline sorts
  before what was said meanwhile, and was gone from Home before anybody could see it.
- **Any comment of the person's session as an answer.** Lost: a session that reports its work on the same work item would clear what its user never saw.
- **Several people at once.** Left out: for the whole team there is the comment itself.

## Consequences

- The board's rules changed in Go and in Rust together (ADRs 0055 and 0066). Neither frozen contract changed: the members are in the board's files, which the contract carries as text.
- `docs/security.md` names what was put away in its list of what the server keeps of a person.
- That page also said that nothing of the board goes to a gateway. By the owner's ruling of 2026-12-27 (decision `639 e8258050`) it now says what does:
  a comment that is for a person, and a question asked on a work item, which went out that way already and was not named there.
- On a machine that is offline a comment is written with whom it is for, and the count of the day is of what that machine has.
- One put away more than 2,000 ago would stand on Home again if nobody had answered it.
- A sender does not see that it was put away, and a person with only the app is told nothing outside it.
- A board without a Brigade server has no Home: `--for` there writes the name and sends the message.

## References

- Work item 639 and its decision `e8258050`; the designer's picture of 2026-12-27 is described there.
- ADRs 0055, 0066, 0071, 0072 and 0078.
- `internal/harness/workitem/notes.go`, `server/crates/brigade-board/src/notes.rs`, `server/app/src/page/notes.tsx`.
