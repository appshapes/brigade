# 0104. Keep an unread message its seven days, and tell its sender when it ends

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

Whoever sends a message reads that it was accepted, which means stored and not read. An unread message was kept for seven days, and a session that is off was let go of seven days after it went off, "with its messages". So a message to a session that had been off for six days had one day. Work item 726 measured it on a Brigade server: a message accepted on day 6 was gone 25 hours later, the session came back as another one, and the sender heard nothing.

The owner decided (`Brigade R3 c7c36b26`, 2026-12-28) that every message has its seven days, counted from when it was accepted, and that its sender is told when it ends unread.

## Decision

On a Brigade server:

- **A session that is off is kept for as long as a message younger than seven days waits in it.** No unread text is kept longer than its seven days, and what the session said of its work goes after its own seven, as before.
- **When a message ends unread, the server keeps a note of it beside the membership that sent it**: the message's id, the session that wrote it, the session it was for with its member's label, and when it was accepted. Never the text or the summary. The note goes once its sender was told, and after seven days in any case; a member has at most a hundred.
- **The member is told, and not the session alone.** The session that wrote it is told while it is on. Otherwise another session of the same member is, with the name of the one that wrote it.
- **It is told once, at a prompt.** The watcher acknowledges to the server only what a prompt has shown, so a session that ends before its next prompt loses nothing. Several are one line with their number. Grok Build shows its model nothing that a prompt hook prints, so it is told at the end of a turn there. A run with nobody at it is not told and leaves the note for another session.
- **On the wire it is an addition that nobody has to know.** `message receive` and `message watch` name the messages (`ended_unread`), and `message ack` ends a note as it ends a message. An older plugin ignores the event, and an older server never sends it.
- **A gateway tells the person.** The Slack gateway says it in the thread the person wrote in, or in their direct message when they used the slash command, the Teams gateway in the thread under their message, and the mail gateway in an answer to their mail. It acknowledges once that is posted or sent, so a Slack that is down is asked again. A post that went out just before the server stopped, or whose answer never came, is made a second time. On Microsoft Teams one whose answer never came is not made again, as with every post there, and a person who has the app no more is told nothing. A webhook's caller is told nothing: it has the message's id and nobody to be told.
- **`brigade inbox release` asks the server first** which of the held messages it still has, says of the others that they are gone, and takes them off the list.

Supabase, which Brigade is leaving, stays as it is: a message ends with its session, and nobody is told.

## Alternatives considered

- **Keep an unread message for 30 days.** Turned down by the owner: other people's text would stay on the server longer.
- **Send the sender a message.** Lost: it would come from nobody, be acknowledged, held and rate limited like one of a teammate's, and could itself end unread.
- **Tell the sending session alone.** Lost: a week later that session has mostly ended, and its user would hear nothing.
- **A note that ends when the server has said it.** Lost: a watcher that stops before the next prompt would lose it.
- **A new request for the acknowledgement.** Lost: a server that is taken back to an earlier version would meet a record in its log that it does not know, and refuse to start. The acknowledgement of a message is one it knows, and of an id that it does not know it changes nothing.

## Evidence

`an_unread_message_has_its_seven_days_whenever_its_session_went_off`, `the_sender_of_a_message_that_ends_unread_is_told` and `what_a_member_is_told_of_ended_messages_has_a_bound_and_an_end`, in `server/crates/brigade-core/tests/rules.rs`, hold the rule. `a_person_whose_message_nobody_read_is_told_so_once_where_they_wrote_it`, `a_person_on_teams_whose_message_nobody_read_is_told_so_once_in_its_thread` and `a_person_whose_mail_nobody_read_is_told_so_once_in_an_answer_to_it` hold the gateways, with the engine's clock moved. The walk of work item 726 with the server's clock moved is what it is checked against.

## Consequences

- A session to which somebody writes each week is kept for as long as they do.
- A server that is taken back to an earlier version drops the notes, and its members are told nothing, as before.
- A team that moves to another server takes no notes along.
- "The same member" is the same installation: a person's other computer is another member of the team, and is not told.

## References

Work item 731, the owner's decision on requirement R3 of the project Brigade, and the measurements on work item 726; [Protocol v1](../protocol-v1.md), sections 4.4.9 and 4.5.9; [the REST contract](../backend-rest-v1.md), section 4; [Security](../security.md).
