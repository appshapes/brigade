# Changelog of the Brigade server

The server, `brigade-server`, is released apart from the Brigade plugin, with its own version and its own tags
(`server-v<version>`). The plugin's changes are in [the repository's changelog](../CHANGELOG.md). The contract
between the two is [`docs/backend-rest-v1.md`](../docs/backend-rest-v1.md).

## [Unreleased]

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **The board's app says which version the server is** (work item 741), as the last line of the menu under your name, where it can be selected and copied. A plugin newer than 0.73.0 says it in `brigade whoami` too, of any server. Members' plugins and the server
  are updated in any order: a server from 0.11.0 on works with every later plugin ([A server and plugins of different versions](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md#a-server-and-plugins-of-different-versions)).
- **The Microsoft Teams gateway is whole** (roadmap item 680). A team gets there most of what it has on Slack: sessions write to people and in channels there, and people answer, see the sessions and write to one first. The four entries below say how.
  A server whose configuration has no `msteams` stays as it was, and so do its Slack and mail gateways. One that had it with 0.19.0 needs no change for people's chats; for channels the app's file is uploaded once more. A session does most of the setup, with
  one page to go by, and people do what takes a person's sign-in ([Microsoft Teams](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/gateways.md#microsoft-teams)). What Teams does not do is said on
  [the member's page](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/people-on-email-and-slack.md#what-teams-does-not-do). It was tried in Teams in a browser, and not yet on a phone.
- **A person on Microsoft Teams can answer a session, see the sessions and write to one first** (work item 687, ADR 0102). In their chat with the bot, an answer that quotes a
  session's message goes to that session, and its next message comes in a thread under it, where the person can write as well. `sessions` shows who is working, and a first line `to:` starts something new. An
  arrow says that a message went on, and where one did not, the bot says why. Whoever adds the app is greeted. Everybody of the directory who has the app can write, its guests included
  ([On Microsoft Teams](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/people-on-email-and-slack.md#on-microsoft-teams)).
- **Sessions and people write to each other in the channels of Microsoft Teams** (work item 688, ADR 0107). A Teams team adds the app, and a session then writes in its channels with `to: #checkout`. Whoever answers in the thread
  reaches the session, with no mention of the bot, and a new message that mentions Brigade writes to one first. `@dana@example.com` in a session's text mentions that person. Microsoft
  sends the server every message of the team's standard channels for this; it passes on those that are for a session, and keeps nothing of the others. Shared channels are not served. It takes the app's file of version 1.2.0
  ([Microsoft Teams](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/gateways.md#microsoft-teams)).
- **A session whose message did not reach an address in Microsoft Teams is told how to mail it** (work item 690, ADR 0109), in a team that has one mail gateway on: the same text, sent to the mail gateway's session, goes to that address
  ([On Microsoft Teams](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/people-on-email-and-slack.md#on-microsoft-teams)).
- **`/sessions` and `/help` in a channel of Microsoft Teams** (work item 689, ADR 0108). Teams lists both after a `/`. Nobody else in the channel sees the command or the answer. Whoever sends the word before Teams has shown its list shows it to everybody, and is still answered alone. Anything else that somebody writes to the bot so goes to no session, and the
  bot says why ([On Microsoft Teams](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/people-on-email-and-slack.md#on-microsoft-teams)).
- **The board's app shows both texts when two people wrote one at the same time** (work item 719, ADR 0103). Both were kept before too, but only a session could show them. The page now says so above the text, on a work item, a roadmap item, a requirement and a project,
  and `See both` shows them beside each other, with their writers and what differs. Anybody in the team keeps one of them or writes one from both. Such a choice has no Undo: the text that was not kept can still be read
  ([Open the board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md)).
- **Every text that a work item, a requirement or a project has had can be read in the app** (work item 719, ADR 0103). In the history, `description changed`, `retitled` and the like lead to a window with each of them, who wrote it and when, what it brought, and a button that copies it.
  So whoever is let in to the board also reads there what somebody has written over, as every member's machine has it.

### Changed

- **An unread message is kept for seven days, and its sender is told when nobody read it** (work item 731, ADR 0104). A message to a session that had been off for days ended with that session, sometimes a day later, and nobody heard of it. Now it has
  its seven days from when it was accepted, whenever the session went off. When it ends unread, a session of whoever sent it says so once at a prompt, with a plugin newer than 0.73.0; somebody who wrote from Slack or Microsoft Teams is told where they
  wrote it, and somebody who wrote a mail in an answer to it. The server keeps which message it was for at most seven more days, never its text
  ([How long the backend keeps a message](https://github.com/appshapes/brigade/blob/master/docs/security.md)).

## [0.19.0] — 2026-12-28

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **A session can write to a person on Microsoft Teams** (work item 686, ADR 0098). The server has a third gateway, off until its operator turns it on
  with a bot in their own Microsoft directory. Whoever adds the app Brigade in Teams can then be written to by their email address, and reads the message in
  their chat with it. This is the first step: an answer there does not reach the session yet, and Brigade is in no channel. A server taken
  back to an earlier version needs `msteams` taken out of the gateways' file first
  ([Microsoft Teams](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/gateways.md#microsoft-teams)).
- **A second account that signs in from somebody's own computer is shown as not confirmed** (work item 718, ADR 0100). Where the person has another account already, the new one was a second person with the same name and no mark. Now the team's owner is asked on `People` whether the two are one, and the name reads
  "(name not confirmed)" until they have answered. An owner who does it from their own computer is asked too, and has no mark. The question says that somebody signed in from a computer that calls its user so ([Say who opens the board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-admin/members/app.md)).
- **Somebody can ask for a decision in the app** (work item 716): `Ask for a decision` on a work item or a roadmap item that is on the lists, on a requirement that is asked for still or on a project's page, or `Shift+Q` on a work item. You write the question, choose whom you ask, and give options if you like, one of them recommended. It stands on
  that person's Home and the work item waits on them until somebody answers; nothing is sent to Slack or mail. The answer comes to your own Home, wherever you asked, and a click takes you to it
  ([The board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md)).

### Changed

- **The two parts of Home have names that tell them apart** (work item 727): `Work that waits on you` is `Waiting on you` now, on a project's page too, and has what cannot go on until you act. `Waits for you` is `Comments and answers`, and has what there is to read. The team owner's line about who is who stands in the first.
- **What the server refuses is gone on with from its notice** (work item 729). `Go on with it` opens the form again, with what you wrote, for a question, a decision, a withdrawal, a requirement and what you say of one, a project and a work item. While that form is open the reason stands in it. Where the page offers the form no more, because the work was closed or the question answered, what you wrote is shown to copy. Before, the notice could lie over the very button it sent you back to.
- **Each button of the owner's list on `People` has its own place** (work item 732), so that every `Name…` stands under the one above it, your own too, and
  every `The same as…`. Before, a row with fewer buttons had them at the right edge.
- **A question that waits lists what can be chosen** among the comments, for everybody and also where a session asked it (work item 716). Before, only the person it asks saw the options. `Write down a decision` stands a line lower, beside `Ask for a decision`, and the button that sends it stays in sight on a small window.
- **Who comes to the board's app for the first time is sent to the page where they sign in** (work item 722). A browser that was never signed in and has never had a board read "You are signed out", with a button. It goes to the sign-in by itself now, and that
  page says that whoever has Brigade on their computer can say "Open our board" to their session instead. Who was signed in before still reads that they are signed out, and what they wrote is still there.

### Fixed

- **An address stays whole when a colleague's computer takes another name** (work item 724, ADR 0101). Beside somebody called "robin" the app shows `robin@example.org` whole. Once that colleague went by another label, it showed the address as "robin", which had been somebody else until then.
- **A server with no sign-in set up says so to a browser** (work item 722). `/app/` answered an error in the form that programs read. It is a page now, which says that the board does not open in a browser there yet, and that whoever runs the server can set
  the sign-in up ([Let people sign in](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/sign-in.md)). A program still gets its error.

## [0.18.0] — 2026-12-28

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing for the update. Copy the server's data directory before it, as before every update: going back from this version to 0.17.0 is not
  free. 0.17.0 makes persons, with no mark, of the computers that wait for the owner's word by the rule that is new here, and takes the mark from whoever was invited under the name of
  somebody who was only invited themselves. Both stay so when the newer server runs again
  ([Keep the server](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md)).

### Added

- **Whoever is invited under a colleague's name is shown as not confirmed too** (work item 707, ADR 0097). The invitation goes through, and whoever opens it reads "(name not confirmed)" until the team's owner has said who they are, on `People` or with
  `brigade board people`. That is so of a name that a colleague goes by or did, of what the app makes of their address, and of somebody who was only invited themselves. Whoever makes the invitation is told so. Before, such a person was shown by the colleague's name with no mark, and an invitation in a name that somebody
  was given was refused ([Say who opens the board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-admin/members/app.md)).
- **A computer that joins under the name of somebody who was only invited waits for the owner's word** (work item 712, ADR 0099), and so does one that joins under a name that somebody had before. The owner is asked whether it is that person's, so somebody who was invited and
  installs Brigade later is on the board once. A computer that waits goes on waiting when the name is given up: before, it was then somebody of its own, with no mark. On `People` the question says "who had that name before" where it is so.
  Whoever joins by an address counts too, `max@example.com` beside somebody invited as Max. Going back to 0.17.0 is not free from here on: it makes persons, with no mark, of the computers that wait by this rule, and they stay so when the newer server runs again
  ([Give a person a name](https://github.com/appshapes/brigade/blob/master/docs/team-admin/members/people.md)).
- **The owner can say of a person, too, that they are somebody new** (work item 707, ADR 0097): each question on `People` whether two are one has a `No` now, and `brigade board part` takes a person with a plugin newer than 0.71.0. So somebody with no session, and somebody who came with a board from another server and never joins here, can be answered.

### Changed

- **Six small things of the pages `People`, `Projects` and `Lists`, and of "What changed"** (work item 710). Where a person's buttons have a line of their own, the words under the name take all the
  room beside the sessions, your own `Name…` stands on that line too, and the questions that wait for the owner have all their room. What a session says begins with how long ago it was.
  A project's line cuts only the title of what is in progress, never "and 1 more" or a release, and takes a second line where one has no room for them. Finished work that one person did names them once, and that of several has each name under the
  title. `Show` and `Hide` are of one width, so the lists' buttons are in line.
- **The pages keep their form on a computer with wider letters** (work item 715), as a Linux has them. A day of another year stands in one line in the board's rows, so all of them are as high;
  the three buttons beside a person fit the narrowest phone; the choices of "since when" stay inside their window; a star whose work item is gone says so in full; and the buttons of a list
  stay together, however long its name. On `Projects` what is in progress takes a line of its own where its title would be cut to a few letters.

### Fixed

- **On a small phone the whole button `Make a link` can be reached** (work item 715). On the page `People` it ran past the edge of a window of 320 pixels, in Safari and Firefox at least. The field
  beside it gives way now, and so does the one for a new list.
- **A work item that ended has the sign of how it ended** (work item 709). On a project's page, in the search, on a roadmap item and among the stars the sign before a work item went by
  its list alone, so one that was closed while in Doing had the sign of Doing beside the word "Done". Now it is the green tick for what was done, a cross for what was dropped, an hourglass
  for what is put off, and a card with a dash for what ended with nobody saying how. The flag stands before a roadmap item and nothing else, also in "What changed".
- **A key acts on no row that is out of sight** (work item 714). Where an open work item stands alone, as in a narrow window, the rows that were chosen before are out of sight, and a key could still mark them as urgent or
  close them. The keys and the command menu are for the open work item there. Escape closes it, and the rows are there again, still chosen.

## [0.17.0] — 2026-12-28

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** who has not said yet who somebody on the board is, or whose team has just moved to a server: from this release on everybody reads "(name not confirmed)" after those names, until you
  answer on the page `People`, or with `brigade board people` and `brigade board confirm`
  ([What "name not confirmed" means](https://github.com/appshapes/brigade/blob/master/docs/team-admin/members/people.md#what-name-not-confirmed-means)). Everybody else: nothing.
- **Project Owner:** nothing.

### Added

- **Somebody whom the team's owner has not confirmed is shown as that** (work item 692, ADR 0096). In the app `(name not confirmed)` stands after a name wherever it says who wrote, decided or marked something, or who was asked,
  when the team's owner has not said yet who that is, and the face is a dashed ring. The server gives whoever waits an id to write with, so that what they wrote is theirs, without the mark, from the moment the owner has spoken; that takes a plugin newer than 0.70.0 on
  their machine. Whoever signs in to the app while they wait goes on waiting, and the owner can now say of them too that they are somebody new, with `No, two people`. A member who takes a label that a colleague goes by, or went by, is still shown by the one they had, unless the board showed them by it before without the mark. Whoever joins as `bob` where a colleague is `bob@example.com` waits for the owner too, since the app shows both as "bob". Home and People tell the owner that names can read so until they answer
  ([What "name not confirmed" means](https://github.com/appshapes/brigade/blob/master/docs/team-admin/members/people.md#what-name-not-confirmed-means)).

### Changed

- **Going back to 0.16.0** (work item 692): the id that somebody waits with is a kind of record that 0.16.0 does not know. After a normal stop 0.16.0 starts on the directory. After a server that was killed it may not; start this release once, stop it, and then start 0.16.0
  ([Update it](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md#update-it)).

### Fixed

- **A given name can no longer read as a label of somebody who turned out to be a colleague** (work item 692): it is refused when it is given, and stays behind when two persons are joined. Nor can it be what the app makes of a colleague's address.
- **A title keeps its room beside an open work item** (work item 708). In a window between a phone's width and about 1000 pixels, 0.16.0 wrote the titles of the
  board's rows one letter to a line there, and a project's page and the roadmap broke words. Where a page and the open work item have no room for both, the work
  item stands alone now, as on a phone, on every page; a little wider, a row leaves out its day and its roadmap item. When the work item is closed the page is
  where it was, on a phone too, where it went back to another place.
- **The path at the top keeps its words whole** (work item 708), and the title of the work item gives way, where "Board" could be cut to "B".

## [0.16.0] — 2026-12-28

**Who must act**

- **Team Member:** on a server whose team opens the board in a browser, whoever does not want what their sessions say of their work to be read there, also
  by people without a session, sets the plugin's option `share_doing` to `false` before the server is updated
  ([Options](https://github.com/appshapes/brigade/blob/master/docs/team-member/configure/options.md)). Everybody else: nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **"What changed" on a project's page tells the work that was finished** (work item 673). Each day has, after its decisions, releases and
  requirements, one line for each roadmap item: "21 work items are done", with who finished them. It opens to each work item with its own
  person. What was put off or dropped is told the same way, and what was taken up again is not told. The list opens with as many decisions and
  releases as before, whatever was finished that day
  ([What the app shows](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-the-app-shows)).
- **Every project on one page, with all that waits for an answer** (work item 667). `Projects` in the side bar of the board's app is a link now, to a page that
  has each project with how many of its requirements hold, hold in part, do not hold, await a release or were never spoken of, its last release and the
  next, and what is in progress. Below stands every requirement of every project that waits for an answer, under what caused the question, the newest
  first: a release that came out, a work item that was done. Each is answered there, or all of one cause at once, with one undo.
  A requirement that was said to hold with a release that is not out yet is counted as awaiting it, there, on its project's page and in the
  search, and no longer among those of which nothing was said; when its work is done, nobody is asked about it before the release is out.
  `Yes, all 3 are so` on a project's page has an undo too. A team with no project sees nothing of it
  ([What the app shows](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-the-app-shows)).
- **An open work item in Doing says what the session at it last said** (work item 678, ADR 0092). Between its facts and its description stands the sentence that
  a session shows on the roster, when it names the work item's number: in quotes, with whose session it is, how long ago it was written and since when the work is
  in Doing. It follows the session within a second and goes when that ends. With no such session it says since when the work is in Doing, and which day it last changed when that is another.
  So everybody who is let in to the app reads such a sentence, with a session of their own or without; a member who set `share_doing` to `false` shows none
  ([Know what teammates see about your session](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/your-session-on-the-roster.md#the-sentence-under-your-row)).
- **The page People says how many sessions a person has, and what each one says** (work item 682, ADR 0093). A press on `4 sessions` beside a name opens each session's
  sentence, the open work items it names as links, and how long ago it was written. Every sentence of theirs is shown there, also one that names no work item, to everybody
  who is let in to the app; a member who set `share_doing` to `false` has none, and their sessions are counted. The gateways are not there
  ([What the app shows](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-the-app-shows)).

### Changed

- **The people of a team stand in the order of their names** (work item 682). On the page People, and wherever one of them is chosen there, everybody has them by the name that is
  shown, where they stood in an order that nobody could see. For the team's owner those who were removed are last.
- **A row of a narrow board has a second line for its tags** (work item 704). On the board as rows, in a window under 1280 pixels or beside an open work
  item, the tags, the count of comments and the roadmap item stand under the title. Before, a title took up to seven lines there and a tag could be cut in the
  middle of a word. In a wider list nothing changes. On a phone, where they stood there already, they are closer to their title, so more rows fit.

### Fixed

- **In a narrow window the buttons of a person's line stand together** (work item 682). On the page People, `Remove`, or `Yes` to a question who somebody is, could drop below the others by
  itself.
- **Up to ten people have a colour each** (work item 703, ADR 0094). Two people's faces could have colours that nobody can tell apart. There are ten now, somebody who joins
  takes one that is free, and nobody else's changes. With this release a face can change its colour once.
- **The page Lists counts as the board does** (work item 703): "24 open, 1 put off", where it called both open.
  What it asks and says when a list goes counts the work items in it, and calls none of them open.
- **The dialog `Name…` says whom it is about by the whole of their name or label** (work item 703), and not by what stands before the at sign.
- **A row that is dragged looks as it does in its list** (work item 701). Its number and title went 24 pixels to the left when it was taken up, and back when it
  was let go.
- **The day of the last change has one line at every width** (work item 704). 0.15.0 still gave it two in a narrow list.

## [0.15.0] — 2026-12-27

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **Work can be marked as urgent** (work item 677, ADR 0090). One press on `Urgency` of the open work item, or `u` on a card, puts the mark on, and the same
  takes it off. The sign `! Urgent` stands wherever the work item does, and `Filter` finds those alone. On the board and in a search nothing moves; `Your
  work` on Home and the work under a roadmap item have urgent work first. A session marks work with a Brigade plugin newer than 0.68.0
  ([Mark work as urgent](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#mark-work-as-urgent)).
- **A long work item that is done says where its ending is** (work item 668). In the board's app one line above the description leads to the comment that was
  written when the work item was moved to the list for finished work, and says how many came after it. It stands on one with five comments or
  more, where that comment is not the last and was written by the same session or person within ten minutes of the move
  ([What the app shows](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-the-app-shows)).
- **The search finds requirements too** (work item 669). In the board's app the page `Search`, and the box that `/` and Cmd+K or Ctrl+K open, look in the
  label, the title, the text and the comments of every requirement as they do in a work item's. What is found says which it is: a
  requirement has its label, how it stands and its project, and leads to its place on the project's page. On the page `Search`, `R17`, or the project's name with it, finds
  that one first; in the box, requirements stand under a heading of their own after the work items.
  They take no work item's place: each kind has its own fifty and its own count. A requirement of a dropped project is found and says so. Whatever way
  leads to a requirement, the one that was meant has a ring, also where the page cannot bring it to its top; and with the server out of reach the
  box says that, where it said that nothing has the words. A team with no project has the search it had
  ([What the app shows](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-the-app-shows)).
- **What somebody gave you is marked as new on Home** (work item 640, ADR 0089). A dot stands at a work item that somebody else, or a session of theirs, assigned to
  you, at one that waits on you, and at a question that asks you, until you open it. In "Your work" what is new stands before the rest, after what is urgent, and both headings count it, as in "4, 1 new".
  What was given before counts from your last look at Home in that browser, or, in a new one, from a week back
  ([The board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-the-app-shows)).
- **A person has a name on the board** (work item 674, ADR 0091). `Your name in <team>…`, in the menu at your own name, shows you by it in place of your label,
  everywhere on the board and in what you did before too. The team's owner names anybody with `Name…` under `People`, which also says who gave a name and when.
  A name that somebody else on the board has or goes by, or did, is refused. The label stands beside the name where a line says whose word something is. The contract gains
  `/v1/board/name`, and a listed person may have `named`
  ([The board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-you-can-do-there)).

### Changed

- **Going back to 0.14.0** (work item 674): it starts on the directory, after a normal stop and after a kill, and shows everybody by their label again. A
  name that somebody was given can be lost by it, and has to be given again after the next update
  ([Update it](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md#update-it)).
- **The colour of a person's face comes from who they are and not from what they are called** (work item 674): it changes once with this release, and then
  stays when the name changes.

### Fixed

- **Home shows its titles beside an open work item in a narrow window** (work item 684). In a window of about 900 pixels, as with two windows side by side,
  its lines had no room for a title. Home now has one column there, and where that has no room either the open work item stands alone, as on a phone, until
  you close it. Closing one gives the focus back to its line on Home, as every other page did already.
- **A row of the board keeps its height whenever its work item was last changed** (work item 700). On the board as rows, a change of 10 to 59 minutes ago,
  as "48 min ago", and from January a day of the year before, as "Nov 1, 2026", went onto a second line: the row grew, and the rows below it moved. The
  column has room for both now, and what stands before it is a little further left. In a narrow window, or beside an open work item, the
  room is the tags' and the day may still take two lines.

## [0.14.0] — 2026-12-27

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **A comment can be for somebody, and stands on their Home until they put it away** (work item 639, ADR 0087). `For…` under the box of a
  comment, or `@` in the empty box, says whom it is for: a teammate, or yourself. It stands on that person's Home, whoever has the work item, until they write a comment there or
  put it away with `Put away` or the key `h`; `z` brings it back, and it is away in each of their browsers. What a session writes for somebody with a Brigade plugin newer than 0.67.0
  stands there too. The app sends nothing to Slack or mail, and says so before you send
  ([The board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-you-can-do-there)).

### Changed

- **"Waits for you" on Home says what is new** (work item 639): a dot stands at what you have not opened yet, that stands first, and the
  heading counts it, as in "4, 2 new".
- **Going back to 0.13.0** (work item 639): what a person put away is a kind of record that 0.13.0 does not know. After a normal stop
  0.13.0 starts on the directory. After a server that was killed it may not; start this release once, stop it, and then start 0.13.0
  ([Update it](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md#update-it)).

## [0.13.0] — 2026-12-27

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **Do one thing to several work items at once** (work item 634). On the board in the browser a card or a row has a box, seen when the pointer or
  the focus is on it and always on a tablet, and so has the head of a list, which chooses all of that list that the filters leave. What is chosen is closed, moved, assigned
  or put under a roadmap item together, by the pickers that do it to one, which say how many it is. One message tells of it and one undo puts
  it back; what cannot go back, for instance because somebody has changed it since, is counted. By key: Space, Shift with the arrows, and Cmd+A or Ctrl+A. A window of 760 pixels or
  less has none of it ([What you can do there](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-you-can-do-there)).

### Fixed

- **An undo gives a work item its release back** (work item 634). Whoever drops a work item in the board's app, or puts it off, takes it out of the releases
  that are still to come. The undo opened it again and left it out of them; now it is to go out in them again, unless its list or its roadmap item was put off meanwhile, which the page then says.

## [0.12.0] — 2026-12-27

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **The side bar of the board's app can be hidden** (work item 633). On a wide screen a button beside the team's name hides it, and so does
  the key `b`; the page then has the whole width. "Where to go" at the top brings it over the page, as on a phone, and it goes away again
  when you choose a place, press beside it or press Escape. The same button in it, or `b`, keeps it open for good. Your browser keeps
  what you chose. On a phone it is as it was.
- **From Slack and by mail, a person writes to a session by its name** (work item 635, ADR 0084). `to: Login fix` as the first
  line, or `/brigade send "Login fix" <text>` in Slack, reaches the session of that name: the whole name, in any case, and in
  quotes in the command when it has a space. Every address that worked before is looked for first and reaches the same session. When
  several sessions have the name, the message goes to the one that is not offline if all of them are one member's; otherwise
  nothing is sent, and the answer lists them by their five characters. A name that could be an id, or that has an email address
  in it, is not taken. In Slack the answer says which session got the
  message and whose it is
  ([What a person does](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/people-on-email-and-slack.md#what-a-person-does)).

### Fixed

- **The side bar that is brought over the page keeps to the keyboard** (work item 633). When it went away, the focus was lost. It now goes back
  to "Where to go", or on to the page that was chosen. Escape puts it away wherever the focus is, and so does Tab past its end, which
  went on behind it.
- **Escape that is held down closes one thing** (work item 633). In the board's app it went on from a dialog to close the work item that was open
  behind it.
- **A link that Slack makes in a `to:` line no longer hides whom it names** (work item 635). Slack can pass an address in a message
  on as a link, `<mailto:alice@example.com|alice@example.com>`, and the gateway took all of that for the name. It now
  reads the address in it.

## [0.11.1] — 2026-12-26

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Added

- **A project's page says what was decided** (work item 610, ADR 0071). Under each requirement stand the decisions on it, and those that its
  demand and its mark name, in a line each: what was decided, who decided and on which day, or whom an open question asks. One that
  was replaced or withdrawn says so. A demand that is edited keeps its decision, unless it is said to ask for something else.
  A click goes to where the decision stands in whole, with the reasons. What was decided in the work that serves the requirement
  is counted, with a link to that work.
- **"What changed" on a project's page tells decisions apart from wording** (work item 610, ADR 0071). It lists what was decided on
  the project and on its requirements with who decided, a decision that was taken back, and the comments on a requirement, those of
  one day in one line. A roadmap item that was put off or dropped, and so left the releases it was to go out in, is one line.

### Changed

- **The Slack gateway reacts with the Brigade mark** (work item 624, ADR 0081). When it has sent a person's Slack message on
  to a session, the bot's reaction on that message is the workspace's custom emoji `brigade`, where the workspace has one.
  Where it has none, the reaction is the robot head, as before. Whoever wants the mark adds the picture
  `brand/slack/slack-emoji-128.png` to the workspace under that name; the server sees it within ten minutes, with no restart,
  no new scope and no reinstall of the app
  ([The bot's reaction](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/gateways.md#the-bots-reaction)).

### Fixed

- **A key that is held down is one press** (work item 612). In the board's app, Enter or Space held a little too long went on to
  press what had the focus next: a button behind the dialog that it had just closed, or the first one in the dialog that it had
  opened, so a requirement could be answered by accident. It now presses once. Where you write, a key that is held goes on
  writing, and Space goes on down a page. A letter that opens a box, such as `c`, is no longer written in it when it is held.
- **A project's page shows the questions that wait on you** (work items 610 and 612). "Waits on you" there listed only what
  work waits on you for. It now also has each open question that asks you, on the project, one of its requirements or its work, with
  what it asks and a link to where it stands.
- **Home tells of a question before there is any work** (work item 610). In a team with no work item yet, somebody who had
  Home open was not told of a question on a project until they loaded the page again. "Something new waits for you" now stands
  on that first page too: nothing moves while they write, and what they wrote is kept.
- **"My work" with nothing in it says what comes there** (work item 619). It said that no work item fits these filters, to somebody
  who had set none. It now says that nothing is assigned to you, and leads to everybody's work.
- **Whoever uses the keys is not told of them** (work item 619). In Firefox a card opened with Enter was counted as opened with the
  pointer, and after three of them came the hint that a key does it too.
- **Nobody is greeted by their mail address** (work item 619). Somebody who has given no name was welcomed with their address in
  its place. They are now welcomed without a name.
- **A box for text fits its text when the window changes** (work item 610). When a window got narrower after you had written, as on
  a phone that is turned upright, a line of what you wrote was hidden until the next key.
- **The app says when what somebody took back may still be on the board** (work item 620). Somebody added a work item and took it
  back, and the page was closed before the server had answered the second. When they opened the app again more than 20 hours
  later, it rightly sent nothing any more, but it said nothing either, and they believed the work item gone. It is told of
  now, by its number and title, with a way to open it; of a requirement or a project, by the project's name.
- **A text that is put back stays put back when the page is closed at once** (work item 620). When somebody edited a title or a
  description and took that back before the server had answered the edit, and then left the page, the edit was on the board and what
  took it back was lost. The browser asked them first whether to leave; a tab that is killed asks nobody. Now the next page of
  theirs sends both, and nobody is asked.
- **A link to a requirement that is not there says so** (work item 620). It opened its project's page at the top with no word.
- **An answer that somebody else wrote in your name says who wrote it** (work item 610). Above a work item's description, two answers that
  are not alike, and one that came while you wrote yours, were told as the answers of whom they name, also when a teammate's session had
  written them down. It now reads "Kim answered: At noon, written by dana in the coding session booking".

## [0.11.0] — 2026-12-25

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** of a team whose `.brigade.json` has `"board": true`: once the server runs this release, the sessions of
  members whose plugin is newer than 0.65.0 keep the whole board on it, and whoever runs the server can read it. A team
  that does not want that sets `sync.board` to `false`, in every repository, before the server is updated
  ([Turn on the Brigade Board](https://github.com/appshapes/brigade/blob/master/docs/team-admin/configure/board.md)).
  For a team that keeps its board on the server: once its members' sessions have started again, say once who is who, with
  `brigade board people` and `brigade board confirm --move-done`; until then the board shows the labels, as before
  ([Say who is who on the board](https://github.com/appshapes/brigade/blob/master/docs/team-admin/members/people.md)).
  Where the server's operator sets up sign-in, look at `brigade board people` **before** anybody signs in: of two members with
  one label, the first to sign in is that person
  ([Say who opens the board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-admin/members/app.md)).
- **Project Owner:** as the server's operator, before you update: stop the server, copy the whole data directory, with the
  `record.key` in it, and only then put this release in place. Once a member has pushed a change of a board, an earlier
  server does not start on the directory. The way back is then that copy, without what came after it
  ([Update it](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md#update-it)).
  If a proxy stands in front of the server and limits a request's body, let it take 8 MiB, where it was 1 MiB
  ("The server keeps each team's Brigade Board", below).

### Added

- **The board's app is given the decisions on a board** (work item 610, ADR 0071): each stands among the comments of what it is on, the
  board has the questions that wait for an answer in `asked`, and a work item waits on whom one asks. The acts `add-decision`,
  `answer-decision`, `withdraw-decision` and `take-back-decision` write them, always as the word of who is signed in. A search
  finds their words too.
- **Questions are answered in the browser** (work item 610, ADR 0071). A question that asks somebody stands on their Home and above the
  description of its work item, with its options: they choose one or write their own words, say why, and say what is waited on now, and
  the session that asked hears it. An answer that comes second is not lost: the page shows both, and the second can take the place
  of the first. Anybody can write down a decision on a work item, a project or a requirement, with what was turned down, take back
  what they decided, and withdraw what they asked. What was decided is drawn among the comments with why and with what came next
  ([Open the board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md)).
- **The board's app is given a team's projects, their requirements and their releases** (work item 579, ADR 0070): the requests
  `project`, `requirement` and `project-since`, the acts that change them, and with each work item what it serves, what it breaks and
  the releases it goes out in. `project-since` says what changed since a day, with the decision that a mark, a demand or a changed text
  follows from. An answer that was given in error is taken back with the act `take-back-mark`, in the app with `z` right after it or
  with `Shift+Z` on its requirement. Work that its releases
  carried is off the lists.
- **The board's app says how work ended, what is put off and what waits** (work item 609, ADR 0068). Closing asks whether the
  work was done or dropped. What is put off has a view of its own on the board and a place of its own on the roadmap. A work
  item says what it waits on, another work item or a person for something, and whoever is waited for finds it on Home. A
  roadmap item's work is counted in words, `2 done, 10 later, 0 on the lists`. The app gets `state`, `stands` and
  `waits_on` with each work item, and sends two acts more, `state` and `waits`
  ([Open the board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md)).
- **The roadmap in the browser is Now, Next and Later** (work item 612). Where a roadmap item stands follows from the work under
  it: Now while some of it is in progress, with that work beneath it, Next until then, Later when it is put off, and "To settle"
  when nothing of it is left on the lists, with the question whether it has ended.
  `brigade roadmap` says the same in a plugin that has `brigade project`.
  A roadmap item has no list any more, and is not moved to one or added to one.
- **A project's page in the browser** (work item 612). It shows what the project must do and how true each of it is, with
  the work that serves it and the project's own part of the roadmap, and a person says all of it there: how true a requirement is, that it
  is still so, a new one, its texts, its place, what serves it. A work item's page has its project and what it serves, and the roadmap can be
  one project's. A work item that waits on a release says so until that is out, and one that a release carried is off the board, among
  what ended. Once a release is out, the page asks whether what was said for it is so, of each requirement and of all of them in one
  answer. It says what changed since a day, the last seven until another is asked for: what was said, what somebody commented on the project or changed in its texts, what came into doubt and why,
  what came out, and what ended or was put off. A team with no project sees nothing of it but "Add a project" in the
  command menu, which begins its first.
- **The board's app is told of a text that stands beside another** (work item 579, ADR 0069). When two people changed one title
  or description at once, the whole work item has the other in `title_beside` or `description_beside`, with who wrote it, and an
  edit in the app takes the place of the one it shows alone. The app does not show the other yet.
- **The server keeps each team's Brigade Board** (work item 583, ADRs 0056 and 0057). A member's machine can push the
  board's change files to the server and read what is new, and a receive that waits also ends when the board moves:
  section 3d of [the contract](../docs/backend-rest-v1.md). The server keeps every change it is given, in the order it
  came, with the first content of a path for good, and hands on a file it cannot read. Each team's board is one file in
  `boards/` in the data directory, so the nightly copy holds it. A change may be 1 MiB, its request 8 MiB, and one
  member's installation may push 64 MiB of new changes in an hour. `/v1/info` and the answer to a registration name it:
  `board.exchange`.
- **The server knows the people of a team's board** (work item 585, ADR 0059). It gives each person an id that never
  changes, and writes their name and labels into the board as files under `people/`. Which installation is which person is
  its own record, which no file of the board changes: a label makes it only while nobody else has or had that label, and
  the team's owner says the rest, through four requests that nobody else is answered (section 3e of
  [the contract](../docs/backend-rest-v1.md)). For a team that moved in, and for one that was on the server before this
  release, a label ties nobody until its owner has confirmed the list. A team whose board is not on the server has none
  of this. `/v1/info` and the answer to a registration name it: `board.people`.
- **People can sign in to a team's board in a browser, with a Google or a Microsoft account** (work item 586, ADRs 0060 and 0061). It
  is off until you set it up: a client at one provider or both, a JSON file that names the server's address and each secret's
  file, and `--app-config <file>`
  ([Let people sign in to the board](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/sign-in.md)).
  Nobody gets in by an address: each person needs a link that a member made for them, once. The app is under `/app/`. Four requests are new, `/v1/board/open`, `invite`, `withdraw` and `remove` (section 3f of
  [the contract](../docs/backend-rest-v1.md)), and `board.app` is named where people can sign in. It needs a certificate that
  browsers trust.
- **The pages before the board have its look, and say what to do next** (work item 618, ADR 0077). Signing in and joining by a
  link have a button for each provider that the server has, by that provider's own rules for it, and nothing is asked of a provider
  before its button is pressed. A link that was used and one that is over are two pages, for 30 days after its end. Whoever
  stops a sign-in, or signs in with an account that no team knows, tries again on the page that says so, and an invitation still waits.
- **Whatever goes wrong has a page that says what to do** (work item 620, ADR 0079): a server that does not answer, no connection,
  a fault, a page that broke, a team that let you go, an address with nothing at it, a browser that is too old or keeps no cookies. When the server does not answer, the page
  tries again by itself. What somebody was writing is kept in their browser until it is sent, for 30 days at most, also when the tab is closed, and
  but for the last seconds when the whole browser crashes; it goes when they sign out. A fault has a short reference that the server's log has too, on the line that begins `the board's app failed at` or `the board's app stopped in a browser`.
  A browser that asks for `/` is led to the app, and at an address with nothing at it gets a page, where it got JSON; what is under `/v1/` is as it was.
- **The server shows the board in the browser, and keeps it current there** (work item 587, ADR 0063). Whoever is let in sees
  the board, each work item, the roadmap, the lists, the people and a search, and what a session changes is on the page in
  under a second. Each list is in the order that the team gave it (work item 592, ADR 0064). It starts at a page with the
  comments that wait for the person, their own work, what changed and the roadmap, and a person can star a work item or a filtered board (work item 597). The server keeps the stars, at most 50 for each person
  and team, in the order the person gives them: they are in each browser the person signs in to, are shown to nobody else, and go when the person is
  let in no more (work item 600, ADR 0072). Somebody who opens a team's board for the first time is told in a few words what it
  is and offered one place to begin; on an empty board that is the first thing that has to be done. The command menu, the keys
  and the stars are each told of once, when the person has gone the long way a few times. What they put away stays away in each of
  their browsers (work item 619, ADR 0078). The app is
  part of the server's binary and loads nothing from anywhere else. A board that somebody has open takes memory, about
  five times the size of its changes, until an hour after the last request
  ([Memory and ports](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/run-the-server.md#memory-and-ports)).
- **A person changes the board in the browser** (work item 588, ADR 0066): everything that `brigade work-item` and `brigade
  roadmap` change, with their rules. A change is one more file of the board, signed with the person's name, and is on every
  member's machine as any other; plugin 0.65.0 reads it. What is sent twice is done once, also over a restart of the server.
  A change that meets other changes of the board at each of eight tries is sent again by the app, and the server's log has a
  line that names the team.
  Of two people who write one title or one description, the second sees both texts and chooses. One account may write 64 MiB
  in an hour. The team's owner is told in the app what waits for their word, and says there who is who and that everyone has
  arrived. A board whose lists nobody ever changed shows its three lists.
  A list that holds open work goes off the board only from the question that says how much is in it, and whoever changes
  the lists is told what they were (work item 617).
- **A title and a description are edited where they stand** (work item 602, ADR 0067), with nothing to save. The text goes to
  the board when its writer leaves it, when they go to another window or close the tab, and after half a minute without a
  key; a line says whether it is kept. All of an edit is one step to undo. A text that somebody else changed meanwhile is
  never written over: both are shown once the writer leaves theirs
  ([Open the board in a browser](https://github.com/appshapes/brigade/blob/master/docs/team-member/use/board-in-a-browser.md#what-you-can-do-there)).
- **A card that moves is seen to go** (work item 604). A held card leaves its place, the others make room where it would go,
  and a place that a list's order does not allow is said before the card is dropped. A card that a key, a colleague or a session
  moves goes to its new place in sight; with less movement asked for on the machine, it is just there.
- **Several work items are added one after the other** (work item 603), from one place that has the title, the description and
  what each one is given. It can stay open for the next one, and does so by itself under a roadmap item. What was written and
  picked is kept when it is left, and a refusal is said in it, with the text.
- **A key acts on the card under the pointer** (work item 605), with no click and without opening it; a card with a focus that
  one can see comes first. Search and the roadmap are walked by key, and search marks every word in what it found.
- **A snapshot of a server that holds a board is of format 5**, which an earlier server refuses, and says which version
  to run. As long as no member has pushed a change, the directory is one that 0.10.2 starts on.

### Changed

- **The board has Brigade's new logo** (work item 621, ADR 0080): a B of five points and the edges that join them. It stands beside
  the team's name and on the pages before the board, in a form of its own for a light page, a dark one and a small screen, and the
  browser's tab, which had no icon, shows it too.
- **A roadmap item is in no list** (work item 579, ADR 0070). The app is given its `part` (`settle`, `now`, `next` or `later`) in the
  place of a list, and an act that puts one in a list is refused (`is_a_roadmap_item`).
- **The server keeps a connection open after a receive and after the board's two requests** (work item 583, ADR 0056), so
  the next one saves the round trips of a new connection. It still closes the connection after every other answer, and a
  kept one that is not used for 60 seconds.

## [0.10.2] — 2026-12-13

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** nothing.

### Changed

- **The Slack gateway marks a message it sent on with 🤖** (work item 558). When the gateway sends a person's
  Slack message on to a session, it puts the reaction `robot_face` on that message. Before, the reaction was
  `eyes`, which many people use, so the mark was not clear. `robot_face` is a standard Slack emoji: no
  workspace needs a custom emoji.

## [0.10.1] — 2026-12-07

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** as the server's operator, update to this release once it is published, as always: stop the
  server, replace the binary, and start it on the same data directory
  ([Update it](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md#update-it)).
  It carries the fix of two advisories in the JSON parser the server reads requests with ("The JSON parser is
  one without two published faults", below).

### Fixed

- **The JSON parser is one without two published faults** (work item 557). The server parses JSON with
  serde_json, and its members with `RawValue`. serde_json 1.0.154 has two faults, published as RustSec
  advisories since the server's last green run of 2026-12-04: RUSTSEC-2026-0649, where a `RawValue` taken
  from a parsed map can hold text that is not one valid JSON value, and RUSTSEC-2026-0650, where crafted
  input can overflow the stack past the parser's nesting limit. The build now locks serde_json 1.0.157,
  which fixes both, and pin-project-lite 0.2.19 in place of 0.2.17, which was yanked. Whether a request to a
  running server reaches either fault was not measured.

## [0.10.0] — 2026-11-22

**Who must act**

- **Team Member:** nothing.
- **Team Admin:** nothing.
- **Project Owner:** as the server's operator, stop the server and copy its data directory before the first
  start of this release. Nothing promises that a 0.9.0 starts again on a directory this release has written
  to, so that copy, with the 0.9.0 binary, is the way back
  ([Update it](https://github.com/appshapes/brigade/blob/master/docs/project-owner/server/keep-the-server.md#update-it)).
  Leave the room where the driver
  directory is as it was, 201 MiB or `--shm-size=256m`: the server needs it for as long as its data
  directory holds what 0.9.0 recorded, and 21 MiB after that ("The server runs on a later Cavalry", below).

### Changed

- **The server runs on a later Cavalry, and its log is smaller** (work item 387). The Cavalry the feed is
  built on moves from the commit `620a2e29` to `d265af82`. The feed's terms are 1 MiB where they were 16 MiB,
  and the feed no longer reads itself to keep taking appends. For an operator:
  - **Update as always**: stop, replace the binary, start on the same data directory. The directory a 0.9.0
    left opens in place, stopped or killed, and the server reads back what that release recorded; a test
    starts this build on such a directory. **Take a copy of the data directory before the first start**:
    Cavalry's files are in a later format once this release has written to them, and nothing promises that
    a 0.9.0 starts on them again. The copy, with the 0.9.0 binary, is the way back.
  - **Shared memory**: a server needs 21 MiB of room where its driver directory is (`/dev/shm` by default),
    where it needed 201 MiB. It still needs the 201 MiB for as long as its data directory holds what 0.9.0
    recorded, which is until snapshots have covered those recordings and the feed has been rolled past them;
    the server checks before it opens the directory, and ends with the number when the room is short, with
    nothing in the directory changed. A container started with `--shm-size=256m` needs no change.
  - **After a crash** the log ends at the last position that had reached the disk, where it used to end at
    whatever had been written. Nothing an answer was given for is lost, as before.
  - No option changes, and no request or answer changes.

### Fixed

- **A stop in the server's first moment is a stop** (work item 374). The server wrote its address file and its
  `listening on` line before it listened for `SIGTERM` and `SIGINT`. A stop that arrived in between ended the
  process by the signal itself: no last snapshot, and a status of signal 15 where a stop ends with 0. Nothing
  that had been answered was lost, since the log holds it and the next start reads it. A unit that is stopped
  the moment it has started, or a script that stops a server as soon as the address file is there, now gets a
  stop like any other. A stop that comes just before the server is up ends the start there, with `stopping: the
  stop came before the server was up`, and the server does not first say that it listens. A stop while the log
  is still being read ends the process by the signal, as before. No option, no file and no format changes.
- **A start no longer fails on a log that ends in a term's padding** (work item 375). On the Cavalry feed, a
  server that was killed in the moment after an append met the end of a term, about 200 µs every 16 MiB of
  feed, could leave a recording whose last bytes are padding. A start on it then ended with `the replay of
  recording <n> was let go of at position <p>, before it was read to its end`, on a directory that was whole,
  whenever two messages from the driver came in one order and not the other: 9 of 12 starts in a measurement.
  Each start had the same odds, so the server came up after some tries, and nothing was lost. The reader now
  takes such a recording as read. Nothing changes for a server on the file log, and no file or format changes.

## [0.9.0] — 2026-11-15

### Added

- **The operator removes a team from a server** (work item 332, ADR 0011). A team's reference is public: every
  committed team file carries it. On a server that asks for no creation token, a stranger could take a team in
  under a reference that is not theirs, with a join secret of their own invention; the team whose reference it
  is was then answered `conflict`, and no command of the operator's helped. `--set-owner` names a member, and
  the real team had none there; `--take-back` gives the team a new secret, and the real team comes in under
  its own. Now `brigade-server --data <dir> --remove-team <team_ref>`, run between a stop and a start as those
  two are, removes the team that holds the reference, and the reference is free: the real team's take-in is
  answered as on a server that never held it. A server that asks for a creation token was never exposed.
- **What it removes.** The team with everything the server holds of it: its name, the hash of its join secret,
  its owner, every membership it ever had, with the bans among them, every session with the messages it held,
  the ticket of its open move, the retry key it kept, and the record of where it went. It is one entry of the
  log with one record, `team.removed`, so the log holds all of it or none. Nothing brings the team back: copy
  the data directory first where there is doubt.
- **It says what it removed**, in one line: `removed team "ops" (<reference>) with its 2 members: it was owned
  by <principal reference> ("mallory"), and its reference is free`. The members are the ones its roster
  showed. A team that recorded where it went adds `and the record of where it went`, a team nobody owned says
  `it had no owner`, and one with no member says `with no member`. The line is on the terminal of whoever ran
  the command and not in the service's journal, and the server holds nothing of the team afterwards: it is the
  one account of what was removed. No secret and no hash of one is in it.
- **What it refuses**, with no team removed:
  - A reference the server does not hold: `the team was not removed: not_found: the server holds no team of
    that reference`, status 1. The reference is compared exactly as it was typed: another case, and a space
    before or after it, name no team.
  - A `--data` that is not a server's data directory: `the team was not removed: <dir> is not a server's data
    directory: it holds no record.key, which a server makes on its first start`, status 1. Nothing is made
    there, so a path that was typed wrongly does not become a server's directory, and the refusal does not
    blame the reference. The other commands make the directory, as they did.
  - A server that runs on the directory: `another server is running on <dir>`, status 1.
  - `--remove-team` given twice: `--remove-team is given once: one run removes one team`, with the usage and
    status 2, and neither team is removed. The other options are read as they were.
  - Any other of the operator's commands beside it, and any option that serving takes: the usage and status
    2.
- **The reference is then free for anyone**, the stranger included, for as long as the server asks for no
  creation token. So the removal is followed, before the start, by the operator's own take-in of the real
  team with the secret file its admin sent (`--import-team`): the reference is then that team's when the
  server serves again, the stranger's take-in is the one that is refused, and its admin's take-in is answered
  that the team is there and that it owns it. Only a server that is started with `--create-token-file` can
  leave that step out. The Project Owner's page carries the step in the command block itself.
- **What a member of the removed team is answered.** The server still knows its credential: a credential names
  a principal, which may be a member of other teams on the server, and those are untouched. That principal is
  no member of the removed team, and reads what any caller reads about a team that does not exist:
  `unauthorized` (403), `not an active member of this team`, for the team and for a session it had there, and
  the uniform `not_found` for such a session where it is still a member of another team. The team's secret
  joins nothing, and `/v1/team/leave` answers `left: true` as it always does.
- **The gateways.** The command reads no gateway configuration and leaves what the gateways keep for
  themselves, in `gateway/` of the data directory, as it is. There are two cases.
  - **The stranger's.** The configuration's entries are the real team's: its gateways were never members of
    the stranger's team, and nothing of theirs is removed. The entries stay. While no team of the reference
    opens to their secret, the server says one line for each gateway, which names the team by its reference:
    `the slack gateway of team <reference> could not finish a turn: unauthorized: join secret rejected`. They
    join by themselves once the real team is there: at the start after `--import-team`, and within a minute
    of its admin's take-in on a server that runs.
  - **Gateways that were members of the removed team**, where no team of that reference is coming back. They
    go with the team, as the members they are. The operator takes the team's entries out of the configuration
    before the start, and changes the request URLs at Slack and the webhook at the mail provider: leaving an
    entry out of the file changes nothing there. With the entries left in, the server starts and serves
    everything else, and says for each gateway `the slack gateway of team ops could not finish a turn:
    unauthorized: not an active member of this team` and `the slack gateway of team ops could not join its
    team again: unauthorized: join secret rejected`.
- **It frees a reference and erases nothing.** The command writes a snapshot that holds nothing of the team.
  The snapshots before it that are still kept, until two later ones have replaced them, and the log's earlier
  entries go on holding the team, its messages and the ticket of a move it recorded: the file log keeps every
  entry, and the feed lets a recording go only once later snapshots cover it. Every copy of the directory made
  before the removal holds all of it.
- **A team that moved away can be removed from the server it left**, once every member has followed. The
  record of where it went goes with the team, so a member who has not followed by then follows nothing.
- No request removes a team: the contract (`docs/backend-rest-v1.md`) is unchanged, and `/v1/info` lists what
  it listed.

### Changed

- **Going back to 0.8.0 after a team was removed.** The removal is a record of a kind a server before 0.9.0
  does not know, and it changes no snapshot's format: a state after a removal holds nothing of the team, so
  its snapshot is of the format it would be anyway, 3, or 4 where another team records a move. Exactly when an
  older binary starts:
  - **On a directory on which no team was removed, 0.8.0 and 0.9.0 start on each other's.** Nothing about the
    directory has changed.
  - **Where the newest snapshot was written after the removal, a 0.8.0 starts**, and holds what the 0.9.0
    held: no team of that reference. It never reads the entry. The command writes that snapshot itself as it
    ends, so this is the directory as the command leaves it.
  - **Where the snapshot of the removal is missing, a 0.8.0 does not start.** It goes back to the snapshot
    before it, meets the entry and ends with status 1: `the log could not be read from the snapshot's
    position, <n>: not an entry: unknown variant `team.removed`, expected one of …`. The line names no
    version to run, because 0.8.0 was released before there was one: it is 0.9.0 or later. To go back all the
    same: start a 0.9.0 once on that directory, which reads the entry and writes the snapshot as it starts,
    stop it, and then start the 0.8.0.
  Measured on 2026-11-15 with a 0.8.0 built from the commit this release's work started from, whose `server/`
  is the tree of the tag `server-v0.8.0`, on directories this build wrote, on the file log and on the Cavalry
  feed: it started and took a team in on a directory as the command left it; it ended as above on one whose
  newest snapshot was taken away; this build then started on that directory, read the one entry and was
  stopped; and the 0.8.0 then started on it and held no team of that reference. 0.9.0 reads the snapshots and
  the log of every earlier release as they are.

## [0.8.0] — 2026-11-15

### Added

- **A server keeps the record of where a team went** (work item 341, ADR 0010). Until now a team that lived on
  a Brigade server could not be moved to another backend with the one command, `brigade team move --to`: a
  member's session follows a team on a record kept by the backend the team leaves, and a server kept none. Its
  members joined the new backend one machine at a time, with the secret file. Now the team's owner records on
  the server where the team went, the adapter, the address and the certificate pin of the backend it went to,
  with the move ticket that backend made, and every active member's session reads that record and follows.
- **Two requests.** `/v1/team/move` records where the team went, or with `clear` alone clears the record, and
  answers the team's owner only: every other caller reads what a stranger to the team reads, for a record and
  for a clear alike, whatever else the request held. A second record takes the place of the first, and a clear
  is safe to repeat. `/v1/team/moved` answers the record to every active member, and carries the ticket only
  to a request that asks for it with `with_ticket`. A member that left, was revoked or was banned reads
  nothing. A ticket that is not a join secret of that team, or is longer than 1024 code points, is
  `invalid_input` naming `ticket`, in words that hold nothing of it.
- **The record changes nothing else.** The team stays on the server as it is. No membership ends, no session is
  closed, and no join, registration or message is refused for it: a member that has not followed yet still
  reaches the team here, and that is how its session reads the record. A rotation of the join secret and a
  transfer leave the record, and the team's next owner clears it. Nothing removes a team from a server yet.
- **`--take-back` clears the record**, in the take-back's own entry of the log, and says so: `took back team
  "ops" (<reference>): ended 3 memberships, cleared the record of where it went, and its new join secret is in
  "<file>"`. The record is the owner's word, and the owner is who the team is taken from: whoever held the team
  could have recorded a move to a server of their own, and every member that came back would have followed it.
  A team that has no record is taken back as before, in the line it always had.
- **The ticket is kept as it was given.** The server keeps the hash of every other secret it is handed. It
  hands this one to the team's members, so it keeps the ticket itself: in its state, in the record of the log,
  which is sealed under the key beside it, and in every snapshot that holds the record, which is plain text.
  Whoever can read the data directory can read it, as they can read every message. After a clear, the snapshots
  that are still kept and the log's earlier entries go on holding it. The server sets no end to that stay: the
  file log keeps every entry, and the feed lets a recording go only once it has been rolled and a snapshot is
  due, so what ends a cleared ticket's use is closing the move at the backend the team went to, or the ticket's
  own end. No line the server writes holds any of it.
- **The server says who recorded where a team went, and who cleared it.** `member <reference> recorded that team
  <name> (<team reference>) moved to <address> (adapter <name>, certificate <pin>): its members' sessions follow
  it there, and the team stays here as it is`, and `member <reference> cleared the record of where team <name>
  (<team reference>) went: no session follows it from here from now on`. The address is the owner's text, cut
  and cleaned as a label is.
- **The record and its clear end the retry key a team keeps for its owner**, as every record of the owner's own
  request does (0.7.0, ADR 0006).
- **`/v1/info` lists `team.move`** beside `team.admin` and `team.take_in`. The two requests are an addition to
  version 1 of the contract that a server may leave out (`docs/backend-rest-v1.md`, section 3c). The bundled
  `rest` adapter carries `team move` and `team moved` from plugin 0.57.0, and the conformance suite holds a
  server to them with cases C-51 and C-52, which `make server-test` now runs against this server on both logs.

### Changed

- **Do not go back to 0.7.0 on a data directory on which a move has been recorded and not cleared.** Exactly
  when an older binary stops being able to start:
  - **Until a team's owner records where the team went, a 0.7.0 starts on a directory a 0.8.0 ran on, and a
    0.8.0 on a 0.7.0's.** There is no new record in the log, and a snapshot of a state that holds no record is
    written as format 3, in the bytes 0.7.0 writes: nothing about the directory has changed.
  - **From the first record of a move, a server before 0.8.0 does not start on that directory.** The record is
    of a kind it does not know, `team.move_recorded`, and the snapshot that holds it names a new format, 4,
    which an older server passes over: it would otherwise read a team that moved as one that did not, and its
    members would stop following with nothing to say so. A 0.7.0 ends with status 1, and what it writes first
    is one of two things. Where a snapshot holds the record, as one does once the 0.8.0 has stopped, started
    again or reached its next snapshot since the record, it writes `the snapshot <file> is passed over: it is
    of format 4, and this build reads formats 1 to 3`, once for each such snapshot it meets before one it can
    read, and then `the log could not be read from the snapshot's position, <n>: not an entry: unknown variant
    `team.move_recorded`, expected one of …`. Where the 0.8.0 was killed after the record and before its next
    snapshot, no snapshot holds the record yet, and it writes the second line alone. Neither line names the
    version to run, because 0.7.0 was released before there was one: it is 0.8.0 or later.
  - **Once every such record is cleared and the server has written a snapshot since**, which a stop does, a
    0.7.0 starts on the directory again: the newest snapshot is format 3, and the entries before it are not
    read. Until that snapshot is written it does not: the log still holds the record.
  Measured on 2026-11-15 with the released 0.7.0, built from the tag `server-v0.7.0`, on directories this build
  wrote, on the file log and on the Cavalry feed: it started and answered on one with no record, ended as above
  on one that held a record, in each of the two cases, and started and answered again after the record was
  cleared and the server stopped. 0.8.0 reads the snapshots and the log of every earlier release as they are,
  and says of a snapshot of a format later than its own which build to run.

## [0.7.0] — 2026-11-15

### Added

- **A running server takes a team in by request** (work item 328, ADR 0006). Until now a team that lives on
  another backend was taken in by the operator alone, with `--import-team` on a stopped server. Now
  `/v1/team/take-in` does it on a server that runs: the caller presents the join secret the team has on the
  backend it leaves, a name and, when it has one, a label. It needs no credential, as a creation needs none,
  and it is allowed exactly as a creation is: a server started with `--create-token-file` asks for that token
  in the `Brigade-Create-Token` header, and refuses a take-in without it in a creation's words, before it
  reads anything of the request beyond that its body is one JSON object. A team the server does not hold is
  taken in under the reference inside the secret, with the secret's hash and never the secret, and in the
  same entry of the log the caller becomes a member and the team's owner.
- **The reference of a team that is taken in is held to 256 code points.** The caller chose it, the server
  keeps it, in its state, in every record of the team and in every snapshot, and BAP/1 gives it no cap:
  without one, a caller the server does not know could have it keep a megabyte with one request. A longer
  one is `invalid_input` naming `join_secret`, in fixed words. A join keeps nothing of what it presents and
  is answered as before, and `--import-team` is the operator's own and has no cap.
- **Whoever takes a team in by request owns it.** The server cannot check who administered a team where it
  came from, so the rule is the one a creation has. The rule of the first join, by which the first member to
  join a team that has no owner owns it, stays for a team `--import-team` took in and for one `--take-back`
  took back.
- **A take-in is safe to repeat, and a team that is here is joined.** Where the server holds the team, the
  request is a join by the rules a join has: the join secret and an open move ticket admit, a ticket never
  makes an owner, a team that has no owner is owned by the first caller whose join may own it, and a refusal
  is counted against a known principal as a failed join is. The answer says whether the team was taken in
  now, `taken_in`, and whether the caller owns it, `owner`. Where the server holds a team of that reference
  under another join secret the request is refused with `conflict` (409) and the reason `other_join_secret`,
  in the words `--import-team` is refused in, and a principal the team banned reads the same. A request that
  is made again without the credential its first answer carried joins as a member, unless it carries the
  retry key of the first (next).
- **A take-in whose answer was lost is made again by the machine that made it.** A take-in needs no credential,
  and the credential of the owner it makes is in its answer alone: when the answer never arrives, nobody holds
  it, and the request made again would join as a stranger. So `/v1/team/take-in` takes one more member,
  `retry_key`: 22 to 128 characters of a credential's alphabet, which the client minted from at least 128 random
  bits. The server keeps the key's hash, never the key, when the request made a principal and made it the team's
  owner, by taking the team in or by the first join of a team that has no owner, one `--import-team` took in or
  `--take-back` took back. A take-in for that team with its join secret, that key and no credential the server
  knows is answered for the principal the first request made, which owns the team, with a new credential, and
  every credential that named it before is unknown from then on. It is made again as often as its answer is
  lost. Another key and no key are the join they were, and no answer says whether a team keeps a key; another
  secret is `conflict`; the creation token is asked for where it was. A key that is not of that form is
  `invalid_input` naming `retry_key`. A request without the member is answered as before.
- **The key ends with the first record that its owner's own request makes**, with its credential: a session
  registered, the credential made unknown, the team's move opened or closed by request, a member revoked, the
  team transferred or left, a team joined or created. From then on the owner holds a credential, and the same
  take-in with the key is the join of a new principal, in the bytes it has on a team that never kept a key: a
  request that arrives a second time takes nothing from an owner that has acted. What the owner reads and what
  it is refused end nothing, and neither does a request of anybody else's, nor `--open-move` and `--close-move`,
  which are the operator's. A team that gets another owner, by `--set-owner` too, keeps no key, and a rotation
  of the team's join secret ends it, as `--take-back` does, which rotates.
- **A team's owner opens and closes its move by request.** `/v1/team/open-move` and `/v1/team/close-move` do
  what `--open-move`, with `--ticket-days`, and `--close-move` do, on a server that runs, and answer the
  team's owner only: every other caller reads what a stranger to the team reads. The ticket is in the answer
  of the request that opens the move, once, and the `rest` adapter writes it to a file of mode 0600 on the
  owner's machine, so no ticket file changes hands. The number of days is `ticket_days`, from 1 to 365, and
  30 when the request names none. A second open puts a new ticket in the place of the one before and says so.
  The requests and the operator's commands are one move: what one opens the other closes or replaces.
- **A team that is taken in counts against the principal that takes it in** as a team it created does: five
  in an hour, and then `rate_limited` with the reason `team_create` (0.6.0, ADR 0004).
- **The server says who took a team in and who moved it.** A take-in leaves `member <reference> took in team
  <name> (<team reference>) with the join secret it has on another backend, and owns it`, and the owner's two
  requests leave `member <reference> opened the move of team <name> (<team reference>): its ticket admits
  until <time>` and `member <reference> closed the move of team <name> (<team reference>): its ticket admits
  nobody from now on`. A take-in made again leaves `member <reference> made its take-in of team <name> (<team
  reference>) again with the retry key of the first: it has a new credential, and the one it had is not known
  any more`. No line holds a join secret, a ticket, a retry key, a credential or the hash of any of them.
- **`/v1/info` lists `team.take_in`** beside `team.admin`. The three requests are an addition to version 1 of
  the contract that a server may leave out (`docs/backend-rest-v1.md`, section 3b); the bundled `rest`
  adapter asks for the capability before each of its three commands, `team take-in`, `team open-move` and
  `team close-move`, and the conformance suite holds a server to them with cases C-53 to C-55.

### Changed

- **A creation token now says who may take a team in as well.** On a server with no creation token, whoever
  can reach it and holds a team's join secret can take that team in and own it there. That moves no member:
  a member's session follows a team only on the record on the backend the team leaves. And because a team's
  reference is in its committed team file, a stranger can take in a team under a reference that is not
  theirs, with a secret of their own, after which the real team's take-in is refused. A creation token closes
  both. No command removes a team from a server yet (`docs/security.md`, section 20).

Nothing about the data directory changes. A take-in by request is the record a creation writes, with one member
more that is written only for a team that was taken in, and the record of a join, with one member more that is
written only when the take-in carried a retry key: the key's hash. A take-in made again is the records of a
credential made unknown, a credential issued and a join, which carries the hash again. The records of a move
that is opened and closed have one member more, written only when the team's owner asked by request. There is no
new kind of record and the snapshot's format stays 3; a team that keeps a key has one member more in it until
the key ends, the key's hash and the owner it is kept for. That is all a snapshot holds of a key: the way from
the owner back to the team is read off it when a snapshot is read, so no snapshot can hold a key that its
owner's own request does not end. A 0.6.0 starts on a 0.7.0 directory and a 0.7.0 on a 0.6.0 one. A
0.6.0 reads past the members it does not know and writes no key in its own snapshot, so a take-in whose answer
was lost, made again after a 0.6.0 wrote one, joins as a member. The operator's commands are unchanged, and
`--import-team` writes the record it always wrote.

## [0.6.0] — 2026-11-14

### Added

- **One member's installation is bounded, with the numbers a team in a Supabase project meets** (work item
  313, ADR 0004). A principal the server knows by its credential creates at most five teams in an hour, and
  opens at most 120 sessions in an hour over all its teams; a session that is resumed opens none and is never
  refused for it. After five joins that failed for their secret within fifteen minutes, over all teams, its
  next join is refused before the secret is looked at, the right one included, until the oldest of them is
  fifteen minutes old; a join that succeeds clears them. Each refusal is `rate_limited` (429) with the reason
  the Supabase backend sends, `team_create`, `register_session` or `join_attempts`, and the wait in
  `retry_after_ms`, which for a join is never under a minute. The numbers are the server's own: there is no
  option for them.
- **Where each is counted.** The teams and the sessions are counted from the record times of the log, so a
  restart keeps the count and a snapshot carries it. The snapshot's format stays 3: a server before 0.6.0
  reads such a snapshot and drops the counts, having no bound to hold against them, and a snapshot written
  before 0.6.0 reads as nobody having created a team or opened a session in the last hour. The failed joins
  are counted in the memory of the process, because a request that is refused makes no record: a restart
  forgets them.
- **What is not counted as a failed join.** A join that cannot be read is told `invalid_input`, held or not.
  And a gateway's join is never counted: a gateway that was put out of its team tries again each minute with
  the file its operator keeps, and joins the minute that file holds the right secret, as before.
- **A caller with no credential is held by none of the three.** It is a new member with each request, so a
  server that strangers can reach can still be filled by them. What holds a stranger is a creation token, a
  server that is not on the public internet, or a limit by address in the proxy in front of it
  (`docs/project-owner/server/run-the-server.md`, "What one member may do in an hour").

## [0.5.0] — 2026-11-13

### Added

- **A team's members can follow it to the server with no command of their own: the move ticket** (work item
  273). A team that is taken in keeps its join secret, but no member's machine keeps that secret, so every
  member ran one join with the secret file. `brigade-server --data <dir> --open-move <team_ref> --ticket-file
  <file>`, run with the server stopped, opens the team's move and ends. The team gets a move ticket: a second
  join secret that lets a member in until the ticket ends, 30 days later unless `--ticket-days <days>` names
  another number from 1 to 365. The ticket is written to the file, readable by its owner alone, and to nothing
  else: it is on no command line and in no line the server writes, and the server keeps its hash only. The
  file must not be there yet, and its place is checked before anything is changed. The operator hands the file
  to the team's admin, who records the ticket on the backend the team leaves; a member's session reads it there
  and joins the server with it. That half is the Brigade plugin's, in the release that carries work item 273.
- **A ticket never makes a team's owner.** A join the ticket lets in is a join in everything else: the same
  request, the same answer, a member under the secret the team has now, and a member the owner banned is
  refused as it is with the secret. But on a team that has no owner it leaves the team without one, as a
  gateway's join does. Every member of the team on the backend it leaves can read the ticket, so the team's
  admin joins first, with the secret file, and owns the team. A ticket that has ended, one whose move was
  closed or replaced and one of another team are refused in the words a wrong secret is.
- **A move ends with its ticket, and is closed by the operator, by another move and by a rotation.**
  `brigade-server --data <dir> --close-move <team_ref>`, run with the server stopped, closes it: the ticket
  admits nobody from then on, and every member that came in with it stays a member. Opening a move for a team
  that has one puts a new ticket in the place of the one before, which is how a ticket whose file was lost is
  replaced, and the command says that the earlier ticket no longer admits. `brigade team rotate-secret` closes
  the team's move in the same entry of the log, and so does `--take-back`: a rotation is how an owner ends
  everything that let anyone in before it. The operator opens another move when this one is to go on.
- **The server says who came in with a ticket.** A member's join with one leaves the line `member <reference>
  joined team <name> (<team reference>) with its move ticket, labelled "<label>"`, and a rotation that closes
  a move leaves `the move of team <name> (<team reference>) is closed by the rotation of its join secret: its
  ticket admits nobody from now on`. Each of the two commands prints one line, as the operator's other
  commands do: the team, the file and when the ticket ends, in UTC. No line holds any part of a ticket.

Nothing about the contract changes: `/v1/team/join` carries a ticket as it carries a join secret, and no answer
has a new member.

### Changed

- **Do not go back to 0.4.x on a data directory on which 0.5.0 has opened a move.** The opening and the closing
  of a move are records of kinds 0.4.x does not know, and 0.4.x refuses to start on a log that holds one. The
  snapshots 0.5.0 writes are of a new format, 3, which 0.4.x passes over: it would otherwise read a team whose
  move is open as a team with none. On a directory where no move was ever opened, 0.4.x passes those snapshots
  over and starts from the newest snapshot of its own that is still kept and the log after it, or from the
  log's first entry where none is kept, and it refuses a log that no longer begins there. 0.5.0 reads the
  snapshots and the log of 0.4.x as they are.

## [0.4.1] — 2026-11-13

### Added

- **The server says who joined, and what its gateways were asked** (work item 313). Until now its lines were its
  start, its snapshots, its stop and its gateways' own turns, so neither a member's first join nor a request
  from Slack could be confirmed from the log. Now a member's own request that creates a team, joins one or makes
  a member its owner leaves one line each, once the log holds it: `member <reference> joined team <name>
  (<team reference>), labelled "<label>"`, with `created` and `owns … from now on` beside it. And every request
  to a gateway's address leaves one: which gateway, whether it took the request, and the status, as in `the
  slack gateway took a request (200)` or `the slack gateway refused a request its Slack app did not sign (401)`.
  The reason is one of ten fixed sentences chosen by the status. Nothing a gateway answered with is repeated,
  because some of it comes from the request, and no line carries a credential, a join secret, a token or a
  message's text. A label is cut at 128 characters and a control character in it is written `?`, so a label
  cannot start a line of its own. The label is what the team's roster shows, often an email address: the
  server's journal is as private as its data directory.

Nothing about the data directory or the contract changes: 0.4.1 starts on a 0.4.0 directory, and a 0.4.0 on a
0.4.1 one.

## [0.4.0] — 2026-11-12

### Added

- **A team's owner administers it.** The three administration commands of the Brigade plugin work on a server:
  `brigade team rotate-secret` gives the team a new join secret and ends the old one, `brigade team
  revoke-member` ends one member's membership, bans it or lifts its ban, or ends every membership that joined
  with an old secret, and `brigade team transfer` hands the team to another member. They are the endpoints
  `/v1/team/rotate-secret`, `/v1/team/revoke-member` and `/v1/team/transfer` of the contract's section 3a, and
  they answer the team's owner only: anyone else reads what a stranger to the team reads. The owner is the
  member that created the team, until a transfer names another. A member that is revoked has its sessions
  closed, and a receive of its that waits is refused within a second.
- **A team that was taken in gets its owner at the first join.** The server cannot check who administered the
  team on the old backend, so the first member to join it over HTTP owns it. A gateway joins inside the server
  and never becomes an owner. A team that 0.3.0 took in and that already has members gets its owner the same
  way, at the first join after the update: a member that joins again with the secret it has owns the team.
- **The operator names an owner.** `brigade-server --data <dir> --set-owner <team_ref> --principal
  <principal_ref>`, run with the server stopped, makes an active member of a team its owner and ends. It is for
  a team whose first join was not its admin's, and for a team whose owner lost its credential. No address of the
  server names an owner this way.
- **The operator takes a team back.** `brigade-server --data <dir> --take-back <team_ref> --secret-file
  <file>`, run with the server stopped, is for a team whose join secret leaked and whose owner is whoever joined
  with it first: that owner can rotate the secret and revoke everyone, which leaves no member to name. The
  command gives the team a new join secret, ends every membership and leaves the team with no owner, all in one
  entry of the log, and ends. The new secret is written to the file, readable by its owner alone, and to
  nothing else: it is on no command line and in no line the server writes. The file must not be there yet, and
  its place is checked before anything is changed. The first member to join with the new secret over HTTP owns
  the team, so the file goes to the team's admin first. A member that was banned stays banned.
- **`brigade team members` says which secret each member joined with**, as `joined_secret_version`: 1 for the
  secret the team was created or taken in with, and one more with every rotation.
- **`/v1/info` lists `team.admin` in `capabilities`**, which the plugin's `rest` adapter asks for before it
  sends an administration command.
- **A gateway comes back by itself after a rotation, as the member it was.** A gateway whose membership ends
  reads its `join_secret_file` again before it joins again, once a minute for as long as it is refused. After
  the owner has rotated the secret and revoked everyone who joined with the old one, the operator replaces that
  file and restarts nothing. The gateway joins with the credential it holds, so it is the same member with the
  same session and leaves no dead member behind, and a gateway the team's owner banned stays out until the
  owner lifts the ban. Only a gateway whose credential the server no longer knows comes back as a new member.
- **A gateway whose first join was refused needs no restart either.** It reads its `join_secret_file` again
  before each attempt, so a file the operator mended is joined with, and it asks a team that refused it once a
  minute instead of every two seconds.
- **One team cannot stop Slack for the others.** A team's owner can now end the membership of the team's
  Slack gateway, by revoking it. While that gateway is out, a message from Slack to a session of any other team
  the gateway serves is carried as before. The roster a person is shown lists the teams that can be reached and
  says under them that one team's gateway is not connected, without naming the team, and so does the answer to
  a message that names a session nobody can find. For as long as a team is left out, a person whose message was
  carried is always told which session it went to and on which team, with the same sentence, however they
  named the session: a name that sessions of two teams answer to would otherwise go to the team that is reached
  without a word. A gateway that reaches none of its teams answers Slack a failure, as it always did, so that
  Slack delivers again once the gateway is back. Mail needs no such rule: a mail belongs to the one team whose
  inbox it was sent to.

### Changed

- **A membership that ends no longer brings back a session that was long gone.** A member that leaves, or is
  revoked, has its open sessions closed. A session whose lease ran out more than a week before, which retention
  had let go of, was closed with them and so kept for another week; it is now left to go.
- **Do not go back to 0.3.0 on a data directory 0.4.0 has run on.** A rotation, a revocation, a ban and a change
  of owner are records of kinds 0.3.0 does not know, and 0.3.0 refuses to start on a log that holds one. The
  snapshots 0.4.0 writes are of a new format, 2, which 0.3.0 passes over: it would otherwise read them without
  the bans and the secret versions they hold. 0.4.0 reads the snapshots and the log of 0.3.0 as they are.

## [0.3.0] — 2026-11-12

### Added

- **A team that exists elsewhere can be taken in with its join secret.** `brigade-server --data <dir>
  --import-team <name> --join-secret-file <file>`, run with the server stopped, writes the team with the
  reference inside the secret and the secret's hash, and ends. The team's members then join the server with the
  secret file they already have, so a team moves from a Supabase project to a server without a new secret and
  keeps its reference. It is an operator's command: no address of the server takes a team in. Members, sessions
  and waiting messages do not come over.

## [0.2.0] — 2026-11-12

### Added

- **The mail and Slack gateways, inside the server.** A person's mail or Slack message becomes a Brigade message
  to the session they name, and a session's message to the gateway becomes a mail or a post, as with the
  gateways of a Supabase project and with the same words. There is nothing more to install: one JSON file,
  named with `--gateway-config`, says where the Slack app's and the mail provider's secrets are and which teams
  each gateway serves, and the gateways are off without it. Slack reaches the server through the Events API at
  `/gateway/slack`; mail goes through Resend or Postmark, whose webhook reaches `/gateway/mail/resend` or
  `/gateway/mail/postmark`. A gateway joins a team with its join secret and is one more member: the plugin's
  skills find it on the roster as they do today, and no plugin release is needed.
- **A reply to a mail finds its thread by the address it was sent to**, on a server too, whose message ids have a
  form of their own.

### Changed, against the gateways of a Supabase project

- A mail or a Slack message is marked as done only once it is, so one that could not be carried, or whose carry
  a stop cut short, is carried when the provider delivers it again; the functions answer such a second delivery
  as already done.
- The mail gateway never answers a mail that comes from its own inbox, public address or From, so an address
  that forwards to the inbox cannot make it answer itself without end.
- Nothing of a request to the two public addresses is read before it is authenticated, beyond Slack's small
  handshake; at most 64 are worked on at once.

### Known limits

- Slack waits three seconds for an answer: past that, a slash command shows a timeout although the message was
  sent, and Slack's next delivery of an event is told to come again until the first is done.
- A Slack signing secret shorter than 32 characters is refused.
- The gateways' own records are in the data directory and are not yet given to a standby.

## [0.1.0] — 2026-11-12

The first release. Experimental: one instance, no standby, and no mail or Slack gateway.

### Added

- **A backend for Brigade with no Supabase project.** One program that keeps every team on its own machine's
  disk: `brigade-server --data <dir>`. It implements version 1 of the backend REST contract, which the `rest`
  adapter bundled with the Brigade plugin (0.52.0 or later) speaks: `brigade team create --adapter rest --url
  https://<host>:8743 …`.
- **What it keeps.** Every request that changes something becomes one entry in an ordered log, a recorded
  [Cavalry](https://github.com/appshapes/cavalry) feed, and is on the disk before it is answered. The state is
  held in memory and written as a snapshot from time to time, so a start reads little. A server that is killed
  keeps everything it had answered.
- **HTTPS three ways.** `--tls-self-signed` has the server make its own certificate on its first start and keep
  it; `--tls-cert` and `--tls-key` take the operator's own; `--tls-in-front` is for a proxy that ends TLS. The
  start line names the certificate's fingerprint, which a team file can pin so that members trust that
  certificate and no other. Plain HTTP is served on loopback only.
- **Open by design.** Anyone who can reach the server can create a team; `--create-token-file` requires a token
  for that. A team is closed by its join secret, as on any backend.
- **Three ways to install.** Binaries for Linux (x86-64 and ARM, glibc 2.36 or later) and macOS (Apple silicon)
  on this release; `cargo install --git https://github.com/appshapes/brigade --tag server-v0.1.0 brigade-server
  --locked`; and the image `ghcr.io/appshapes/brigade-server:0.1.0`.

### Known limits

- One instance. The server's disk is the only copy of its teams.
- No mail or Slack gateway for a team on a server (added in 0.2.0).
- Nothing bounds the teams a server holds, the members a join secret admits or the sessions a member registers.
- Cavalry is pinned to a commit before its first release and needs 201 MiB of shared memory for its driver
  directory; a container needs `--shm-size=256m`.

The operator's pages are [Project Owner › Server](../docs/project-owner/server/README.md).
