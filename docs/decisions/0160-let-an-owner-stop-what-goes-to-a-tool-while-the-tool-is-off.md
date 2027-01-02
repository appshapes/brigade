# 0160. Let an owner stop what goes to a tool while the tool is off

- **Status:** Accepted
- **Date:** 2027-01-02
- **Supersedes:** none

## Context

By ADR 0131 what changes here goes to a board on Trello after an owner's yes, and turning Trello off for the team has it wait under that yes.
The server refused every act on a board while the tool was off, the end of the yes among them, and the page that has its button is not there
then. So an owner who had turned Trello off and wanted nothing to go any more had to turn it on first. What waited could go in the seconds
between the two presses. Whoever turns a tool off in a hurry is the one who needs the end most.

## Decision

- **The end of a yes is taken wherever a yes stands**, from an owner of the team and from nobody else. It does not matter whether the tool is
  on for the team, or whether the operator has taken it off the whole server: the end can only make less go.
- **Everything else goes on being refused while the tool is off**, a yes among it. So nothing can begin there.
- **What waited does not go, nor by a later yes.** Nothing new holds that. No list is kept of what waits (ADR 0131), and only what was written
  after a yes goes. Two things are as they were: a work item that somebody puts on the board after a later yes takes its text and its files
  along (ADRs 0138 and 0151), and a change from a computer whose clock is ahead counts as written at the time that it says.
- **The switch of the tool, on the page People, says where changes go**: with the tool on, that they wait once it is off, and with it off, that
  they wait now and for which boards. There it has the button. Of several boards the window has a box for each, all of them ticked, because
  whoever presses it has turned off the whole tool.
- **It is the same for every tool.** The server's rule and the app's sentences are written once, and a tool has them by its name.

## Alternatives considered

- **Turning the tool off ends the yes.** Then a pause of an hour would cost every board its yes, with what was written meanwhile. Waiting is what
  ADR 0131 promises.
- **A question at the switch, whether changes are to wait or to end.** Everybody who turns the tool off would be asked, and most have nothing
  waiting. The line says what is so, and the button is there for whoever wants it, also later.
- **A button for each board.** A team can have 100 boards, and a column of buttons under one switch would bury the other switches.
- **Letting an owner let go of the board then too**, which also ends the yes. It stays refused, as before: it marks every work item of the board
  as followed no more, and that is work of the server, which waits while the tool is off. With the yes ended nothing goes, and with the tool off
  nothing comes, so there is no need for it here.

## Evidence

Tests on the stand-ins of Trello and of the made-up second tool: a title, a comment, a file and new work are written while the tool is off, and the
yes is taken back. Nothing of it goes with the tool on again, and nothing under a new yes, while the same four written after that yes go
(`what_waited_while_it_was_off_never_goes`). The same is held for Jira with a move and a comment (`what_waited_while_jira_was_off_never_goes`), and
the rule itself for both (`an_owner_takes_a_yes_back_while_the_tool_is_off`). That the whole server takes the end, also without the tool in the app's
file, is in `an_owner_lets_changes_go_to_a_space_of_jira`.

## Consequences

Where the operator lets nothing go to a tool that the server still has, each yes ends by itself (ADR 0159). Where they have taken the tool off the whole server, the yes stands, and the owner's page has no switch for it and so no button. The server takes the request
all the same. Nothing goes while it is so, and the switch is back with the tool.
An act that only makes less go may be asked for with the tool off. Another one that does (the switch for new work, or for files) is not taken, because
the end of the yes ends both.

## References

Work item 911, with the leading session's ruling of 2027-01-02 and the designer's words. ADRs 0131 and 0159. `docs/security.md`, "What goes there".
