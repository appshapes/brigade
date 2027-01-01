# Open the board in a browser

```sh
brigade board open
```

It works on a team whose board is on, on a Brigade server of 0.11.0 or later whose operator has set up sign-in, with a
plugin newer than 0.65.0. On any other team the command says in one sentence what is missing. Run it in your terminal, in a
checkout of the team, or ask your session to: "open the board's app", or `/brigade:board-people open` in Claude Code.

- **The first time**, your browser opens on a page that names your installation, by its label and the day it joined, and
  asks whether it is yours. Say yes, and sign in with Google or Microsoft. From then on that account is you, in every team
  where you do this with it.
- **After that** the command opens the app, and so does the address itself, `https://<server>/app/`. A browser stays signed
  in for 30 days.
- **The link works once, for 5 minutes, and is yours alone**: whoever signs in with it is you. The page your browser opens
  is a file that only your user can read. For somebody else make an invitation, never a link of your own:
  `brigade board invite 'Dana Li'` ([Say who opens the board in a browser](../../team-admin/members/app.md)).
- **When no tab shows**, copy the `file:` address that the command printed into the browser you use on that machine. The command
  asks your default browser and cannot see what it does. A plugin of 0.66.1 or older says `opened:` and prints no address: run
  `brigade board open --no-open`. On a Mac it could give the page to a browser that a test tool runs with no window; a newer
  one has Chrome and Edge open it in your own window all the same.
- **With no browser on the machine**, or with `--no-open`: a terminal prints the link, for the browser of another machine
  of yours. A session prints the path of the file instead, because its output stays in the transcript.
- **A second machine of yours**: run it there too and sign in with the same account. Then both are you, whatever their
  labels are. If the labels differ, what the second one did before is yours once an owner of the team has confirmed it.
- **A second account of yours**, one at work and one of your own for example: `Add another account` in the app.
- `Sign out` ends this browser, `Sign out everywhere` each one you are signed in with.

## What the app shows

- **Home**, where the app starts: `Waiting on you` has what cannot go on until you act, the questions that ask you and the work that waits on you and what for; `Comments and answers` has the comments that are for you or on your work items and the answers to what you asked;
  your own work and what it waits on, what changed last, and how far each roadmap item is. A comment waits
  until you open its work item or answer it. In a browser that is new to you, that is every comment since your own last one.
  A comment that is for you stays there when you have opened it, until you put it away or answer it. A dot says what you have not opened yet.
  The same dot stands at a work item that somebody else, or a session of theirs, assigned to you, at one that waits on you, and at a question that asks you, until you open it.
  In your own work what is urgent stands first and what is new after it, and the heading counts what is new: "4, 1 new". The line under the first eight says how many more are new. A browser that is new to you marks what you were given in the last week.
- **The board**, as columns or as rows (`Display`). `Filter`, or `f`, finds a list, a person, a tag, a roadmap item, what is urgent or words in
  the title as you type, and each filter stands above the board, where you change it or take it off. Beside each value
  is how many work items it leaves, or how many more it brings (`+12`) when another value of its kind is on. The filters are in the address, so
  an address you send shows the same to a colleague who is let in. Each list is in the team's own order
  ([Order a list](work-items.md#order-a-list)), and the list for finished work has the last changed first. A click opens a work item with its description, its
  comments and its history. One that is done and has five comments or more says above its description where the comment stands that was
  written when it was moved to the list for finished work, and how many came after it.
- **Who is at a work item in Doing**, between its facts and its description: what a session last said of it, in its own words, with whose
  session it is, how long ago, and since when the work is in Doing. It is what the session shows on the roster, there as long as it names the work item's number
  ([The sentence under your row](your-session-on-the-roster.md#the-sentence-under-your-row)). Three stand there at most until you press `Show 1 more`. With
  no such session it says since when the work is in Doing, and which day it last changed when that is another.
- **What everybody's sessions say**, on the page `People`: beside a name stands how many sessions that person has now, and a press opens them,
  each with its sentence, how long ago it was written, and the open work items it names as links. A session without a sentence says nothing.
- **How work stands**: `Open`, `Later`, `Ended` and `All` over the board choose between what is on the lists, what is put off,
  what is done or dropped, and everything. The bar says how many more are put off; in a narrow window its words
  give way to signs, and the number stands on `Later`. The sign before a work item says how it stands: how far along its list is, or a green tick when it is done, a cross when it was dropped, an hourglass while it is put off, and a dash when
  it ended and nobody said how. A flag is a roadmap item.
- **What a work item waits on**, on its card and on its page, where the work that waits for it stands too. When something it waits on
  was dropped, the page asks whether it is still needed.
- **What came from Trello**, with the name of whoever wrote it there and `on Trello` behind it
  ([Work that comes from Trello](work-items.md#work-that-comes-from-trello)).
- **What was decided**, among the comments of what it is about: the question, what was chosen and why, what was turned down, who said
  it or that a session decided it by itself, and what is waited on since. One that was taken back, or that something else took the
  place of, stays there and says so first.
- **The roadmap, the lists, who is in the team, and a search** over titles, descriptions and comments, of the work items and of what the projects are to do: `R17`, or a
  project's name and `R17`, finds that requirement first on the page `Search`, and a press leads to it on its project's page. Every word you typed is
  marked in what was found; the down arrow goes from the words into it, Enter opens one, and Escape comes back to it.
- **The roadmap as Now, Next and Later.** A roadmap item is under Now while work under it is in progress, with that work beneath
  it; under Next, in the roadmap's order, until then; and under Later when it is put off. Nobody has to say which: it follows from
  the work. One with nothing left on the lists stands above them, under "To settle", and the page asks whether it has ended.
- **Each roadmap item's work in words**, `2 done, 10 later, 0 on the lists`; a click opens the list of what is left. Those that ended are
  at the end of the page.
- **Every project**, at `Projects` in the side bar of a team that has one, or `g o`: each with how many of its requirements hold, hold in part, do not
  hold, await a release or were never spoken of, its last release and the next, and what is in progress. Below stands
  every requirement of every project that waits for an answer, under what caused the question, the newest first, with whatever else has it in doubt. What is answered
  keeps its place, and what comes meanwhile is told of above and comes in at a press.
- **A project's page**, below it in the side bar: what the project must do, and over that, folded, `What it is for` and `What it is not to do`.
  Press one to read or edit it. It is open by itself only where a text of yours or somebody else's waits for you, and what a project is for also while it has no requirement.
  Each requirement says in words how true it is, `Holds`, `In part`, `Not yet`, `No longer`, `Awaits` or `Not said`,
  since when and who said it, and which work serves it. `Awaits` is one that was said to hold with a release that is not out yet. What was decided on it, and what is asked there still, stand under it in a
  line each: who decided and the day, and a click goes to where the decision stands in whole. What was decided in the work that serves
  it is counted there, with a link to that work. A number over the requirements shows those of one kind alone. Beside them stand the
  project's own roadmap items. `Add a project` in the command menu (Cmd+K or Ctrl+K) begins one, also the team's first.
- **What changed**, below them: what was said of its requirements, what was decided on them and on the project, by whom, the comments
  on both, which of the project's texts were changed, which requirements came into doubt and why, which are new, which releases
  came out or were taken back, what work did not go out in one or breaks a requirement, and which roadmap items ended or were put off, in the last
  seven days. After these, each day has the work that was finished, put off or dropped, one line for each roadmap item: "21 work items
  are done", with who finished them. Press it for each work item, with its own person where several finished them. A work item counts from when it was moved to the
  list for finished work, by whoever moved it; closing it later changes neither, and one that is taken up again is not told. Press `The last 7 days` for another day, such as the one a release came out on. The day is in the address, so you
  can send it. A line at the top of the page says how many changes there are, and goes to them.
- **What comes out next**, beside the requirements: each release that is not out yet, with how much of its work is done. Press one to see that work. Of more than six you see
  those whose work is all done and those somebody works on, five at most, and a press on the line below shows the others. Where the page is one column, as on a phone, this stands
  further down, and the line at the top says what is next.
- **What a release carried**: press its name on the project's page, at the top (`Released: 0.73.0.`), under `Comes out next` or `What changed`, or
  where the page asks whether something is so since it came out. It opens beside the page and says the day it came out, what its
  [notes](projects.md#keep-its-releases) say, each work item it carried, or is to go out with it, by the roadmap item it is under, and which release came before. Under a roadmap item it also says how many more
  of its work items are not in this release. It has an address of its own, which you can send.
- **What waits for an answer** is asked under its requirement: whether it is still so after work on it was dropped or its words were
  changed, whether it holds now that the work that serves it is done, and whether what was said for a release is so now that it is
  out. When several were said for one release, one answer above the requirements confirms them all.
- **The roadmap of one project** is one press on the roadmap page, and has an address you can send.
- **What you star**, in the side bar: a work item, a roadmap item, or the board with a filter. Drag a star to another place, or
  press Alt+Up or Alt+Down on it. `g 1` to `g 9` open the first nine. Your stars are in each browser you sign in to, and
  nobody else in the team sees them; whoever runs the server can.
- **Hide the side bar** (a Brigade server from 0.12.0) with the button beside the team's name, or with `b`, and the page has the whole width. `Where to go`, at the top
  left, then brings it over the page. `b` again, or the same button in it, keeps it open. A phone's screen always has it behind
  `Where to go`.
- **The team's own picture** stands left of its name, on a Brigade server from 0.75.0 on, when an owner of the team has [set one](../../team-admin/configure/team-picture.md).
- **Your first time** on a team's board: a few words on what it is, with one place to begin. On an empty board that is a box for
  the first thing that has to be done. Later, when you have gone the long way a few times, the app tells you once each of the
  command menu, the keys and the stars. Press `Got it`, and it is not said again, in any browser you sign in to. `?` has all three.
- **It stays current by itself**: what a session or a colleague changes is there in under a second, in every tab.
- **`?` lists the keys**, and Cmd+K or Ctrl+K finds every command. A key acts on the card that has the focus, else on the one
  under the pointer, which stays closed. The arrows, `j` and `k` go from card to card, and from row to row on the roadmap and in a search.

## The timeline, in trial

`Timeline` stands in the side bar when an owner of your team has turned it on for you, on a Brigade server from 0.75.0 on ([Try a new part of the app first](../../team-admin/configure/features-in-trial.md)). It shows
which work items were written on along a day of yours.

- **A row is a work item**, the one that was written on last at the top. A round point is a comment, a diamond a change, and a number several of them close together.
- **Point at one** to see when it was written, by whom, in which session and what. Press it, and the work item opens beside the page at that entry; a number opens it at the first of its entries.
- **The arrows beside the date** go to the day before and after. `List` has the same entries in words.
- **`<number> from its beginning`**, while a work item is open beside the page, shows all its entries, with a row for each session that wrote on it. They stand in their order and not to scale. A phone has no room for it.
- **By keyboard**: up and down go from row to row, the right arrow from a name to its marks, and Enter opens.

No point means only that nothing was written on a work item then. It does not mean that nobody worked. What is written on projects, requirements and releases is not on this page.

`Only some of the team have this page` stands there when an owner of your team chose people. A link to it that you send to somebody without it opens the board, with the work item that the link has open beside the page.

## Files, in trial

Pictures and other files stand on a work item when an owner of your team has turned **Files** on, on a Brigade server from 0.77.0 on ([Try a new part of the app first](../../team-admin/configure/features-in-trial.md)). Everybody in the team can open them, add some and remove them.

- **Add one** with `Add a file` beside `Edit`, or drop it on the open work item. A picture that you copied is added by pasting it there.
- **Paste a picture into the description** while you write it, and it stands where the cursor was. **Into the box for a comment**, and it goes with your comment, as every other file does that you paste there. It stands under the box until you send it, and you can leave it out again.
- **See it large, or read it:** press a picture, or a text such as a log or a `.md` file. The arrow keys, or a swipe, go to the next one, and the way back closes it. Every other file is downloaded, a PDF and an SVG among them.
- **Remove it** there, or with the cross in its line. It is closed for everybody at once. `Put it back` stands in the history of the work item for 30 days; then the file is deleted.
- **A card with a clip** beside its number has files.

The server says how large a file can be, 25 MB unless whoever runs it chose otherwise. One that is on its way shows how far it is. When it breaks off, `Go on` sends the rest. Keep the page open until it is there.

**What a camera wrote into a picture**, such as the place it was taken at, is taken out before the picture leaves your browser:

- Out of a JPEG, a PNG and a WebP, in every browser.
- Out of a HEIC, which is how an iPhone keeps its photos, where your browser can draw one, as Safari can. It is added as a JPEG then, which everybody on the board can see.
- Out of nothing else. A HEIC that stays one, a film, and any other kind of picture, such as a GIF, a TIFF, an AVIF or a camera's raw file, go up as they are, and the app tells you that such a file may show where it was taken. It goes by the kind alone and looks for nothing in the file.
- An SVG, a PDF and every other document go up as they are too, with whatever is written in them, and nothing is said of it.
- Not out of what a session adds.

Look at what you add as you would at a comment: everybody who can read the board can open it and keep a copy.

## What you can do there

Everything that `brigade work-item` and `brigade roadmap` do: add, edit, move, place, assign, tag, comment, close, put off and reopen a
work item, say what it waits on, order the roadmap, and name, order and hide the lists. Drag a card to another list
or to another place in its own, or press the key that `?` shows. The other cards make room where the one you hold would go; where a
list has an order that is not the team's, the card says so and which list it goes to. Escape puts it back. Once a card is
placed the page says where it is, and with a filter on also where it is among all: `351 is 2 of the 3 shown in Todo, and 35 of
36 in all`. After a move on the roadmap it says so too: `12 "Bill by the month" is 2 of 4 under Next on the roadmap`. A row
there is dragged by all of it, and on a phone by its handle.

- **`c` adds a work item** from anywhere: its title, its description, and below them its list, person, tags and roadmap item, each of
  which opens what picks it. Cmd+Enter or Ctrl+Enter adds it. With `Add another after it` switched on, that empties the text, keeps the
  rest and waits for the next one; `Shift+C` on a roadmap item, or the `+` beside `Under it`, begins so. When you leave it, with
  Escape for instance, what you wrote and picked is there when you press `c` again; with nothing written, the next one begins anew.
  When the board does not take one, it says why in the same place, with your text in its boxes, or beside them when you had begun the
  next one.
- **Your change is there at once**, and with everyone else in a moment. It has your name, and every session of the team reads it as it
  reads any other.
- **Do one thing to several work items** (a Brigade server from 0.13.0). Point at a card and tick the box beside its face, or press Space on it; Shift with a click or
  an arrow takes all on the way. The box at the head of a list, or Cmd+A or Ctrl+A, takes all of that list that your filters leave. The
  bar at the foot says how many are chosen, and closes them, moves them, assigns them or puts them under a roadmap item, as `x`, `s`, `a` and
  `p` do. One `z` puts them back. What cannot go back, for instance because somebody has changed it since, stays,
  and the page says how many and why. What the board does not take is still chosen, and
  the page says why. Escape lets go. On a tablet the boxes are always seen; a phone has none.
- **Closing asks how it ended**: done, or dropped. `x` asks it, and 1 or 2 answers. `l` puts work off until later and takes
  it up again, and so does moving it to a list ([Say how it ended, or put it off](work-items.md#say-how-it-ended-or-put-it-off)).
- **`Shift+O` says which release it goes out in**, in a project that has releases. Work under a roadmap item goes out in that one's release, and says so: `1.5, as its roadmap item`. Pick
  another for a work item that goes out by itself, or `None of its own` to let it follow again ([Keep its releases](projects.md#keep-its-releases)).
  One that goes out in two or more releases has a tick at each of them: a press sets it or takes it away, and `Done` ends it.
- **`w` says what it waits on**: a work item, by its number or its words, or a person, with a few words that say what for. It is
  then on that person's Home, marked as new, as is a work item that you assign to them. Nothing of it is sent to Slack, Microsoft Teams or mail.
- **Answer a question that asks you** where it stands above the description of its work item, or from Home with `Answer`. Choose one of its
  options, or `Something else` for your own words; say why if you like, and what it waits on now. `q` goes to the question, 1 to 8 choose,
  and Cmd+Enter or Ctrl+Enter sends it. The session that asked hears your answer. When somebody was faster, the page shows their
  answer beside yours, which is still there, and `Answer` first takes you to theirs: press it again if yours is to take its place. When two answers are not alike, the question asks again.
  An answer that somebody else's session wrote in a person's name says who wrote it.
  A question to somebody else has its options among the comments, and `Answer it`: anybody in the team can.
- **Ask somebody for a decision** with `Ask for a decision` under the comments of a project, of a requirement that is asked for still, or of a work item or a roadmap item that is on the lists, or with
  `Shift+Q` on that work item: the question, whom you ask and, if you like, up to eight options, each with what speaks for it, and one that you recommend.
  It stands on that person's Home, and a work item waits on them, until somebody answers. It is not sent to Slack, Microsoft Teams or mail. `z` right after it withdraws it. When somebody else has
  answered it, or decided it another way, a line on your Home says so, wherever you asked, until you open it; a browser that is new to you has those of the last week. On a work item of your own that line gives way to a later comment there. A question that a session asked is answered to that session, and has no such line.
- **Say whom a comment is for** with `For…` under its box, or by typing `@` in the empty box: a teammate, or yourself. It stands on that person's Home,
  whoever has the work item, until they put it away or write a comment there. What you write in the app is not sent to Slack, Microsoft Teams or mail; what a session writes for
  somebody is. The whole team can read it, whomever it is for. One for yourself stays until you put it away, and nothing is sent.
- **Put away a comment that is for you** with `Put away` beside it, on Home or in its work item, or with `h`. `z` brings it back. It is
  away in every browser you sign in with. Nobody is told that you put it away.
- **Write down a decision** that nobody had asked for on the board with `d`, or beside `Comment`: the question, what you decided, and
  what you turned down. It is written down as your word; what somebody else said, their own session or yours writes down
  ([Write down what was decided](decisions.md)). `Take it back` stands under what you decided, and `Withdraw the question` under what you asked;
  `z` right after it has the question ask again.
- **Say how true a requirement is** with `s`: it holds, it holds in part, with what it does and what it does not, it does not hold, or
  it is dropped; since today, since another day, or since before anybody kept this. `Shift+Y` answers a doubt with "still so". When work
  you close serves a requirement of which nobody has said anything, the page asks at once whether it holds.
- **Answer what waits, of every project in one place**, on the page `Projects`: `Yes` or `No` beside each, or one answer for all that one
  release or one work item put in doubt, once all of them are in sight. One `z` takes that answer back for all of them. What
  nobody ever said anything of is answered one by one.
- **What was said of a requirement in error is taken back** with `z` right after it, or later with `Shift+Z` on its requirement, which shows
  what was said last, each answer with who gave it and when. What was said before it counts again, and what it had settled is asked
  again. With an answer on how true it is goes every "still so" said of it, and the page says whose those were. The history keeps all
  of it. An older answer is taken back in a session ([a project and its requirements](projects.md)).
- **Add a requirement** with `Shift+R`, and a project from Cmd+K or Ctrl+K. On a project's page
  `Rename the project` and `Drop the project` are there too; without a keyboard, press your name and then `Commands`. Edit a requirement with `e`, comment with `m`, say which
  roadmap item serves it with `p`, and put it under a heading with `t`; Alt+Up and Alt+Down move it. When you edit one that holds, the
  page asks what you changed: its words alone, and what was said of it stays, or what it asks for, and a new requirement takes its place.
- **`z`, Cmd+Z or Ctrl+Z takes back** what you did last, but for a comment. The page says which work item that was and where it
  is, with a button that opens it.
- **Click a title or a description to edit it**, or press `e`: the cursor is where you clicked, and Markdown is read. Nothing
  needs saving. Your text goes to the board when you leave it, with a click somewhere else, Escape, or Cmd+Enter or
  Ctrl+Enter; when you go to another window or close the tab; and when you have not typed for half a minute. The top of the
  work item says whether it is kept. `z` puts back the text from before the edit, all of it.
- **When somebody changed a title or a description while you wrote**, nothing is lost: a line says so, and when you leave the
  text you see both, and choose or put them together.
- **When two people wrote one text at the same time**, and neither had the other's, both are kept, and the page says so above the
  text (a Brigade server newer than 0.18.0). `See both` shows them beside each other, with what differs underlined. Keep one, or
  write one from both; anybody in the team can. It is so of a title, a description, a requirement and what a project is for or not to do.
  `z` does not take that back, but the one that was not kept can still be read.
- **Read what a text was before** (a Brigade server newer than 0.18.0): in the history, press `description changed`, `retitled` or
  the like. The window has every one there has been, the latest first, with who wrote it, when, and what it brought, and `Copy`
  beside each. So what somebody writes over is not gone: do not count on that to take a secret off the board.
- **When the board does not take a change**, it goes back to how it was, and the page says why. What you wrote is still
  there to copy.
- **A list that somebody took away** while it still held work stays on the board until that work has gone to another list. A card in it
  says so when you try to place it there.
- **With no connection** the page says so and sends what you did once it is back, for an hour. Leave the tab open until then.
- **You can say what the board shows you as.** Press your name at the foot of the side bar, then `Your name in <team>…`. Everybody in the team sees it, on
  what you did before too. Your address stays on the page `People`, beside a decision that is yours, and as what teammates message you by. An empty name gives it back.
  In a session it is `brigade board name me 'Rjae'`. An owner of the team can name you too, and `People` says who gave the name. A name that a teammate has, or had, is not taken.
  The same window has a line for what you do, which stands under your name on `People`.
- **You can invite somebody** under `People`. If a colleague goes by the name you write, or did, the page says so: whoever opens the link then reads "(name not confirmed)" until an owner of the team has said who they are. An owner also removes people there, says who is who, and can [make somebody else an owner](../../team-admin/members/owners.md): while something
  waits for an owner, every page of their app says so.
- **"(name not confirmed)" after a name** means that no owner of the team has said yet who that is: somebody joined or was invited with a name that is or was a colleague's, or reads as one, or the
  team has just moved to this server. An owner ends it on the page `People`, and then what they wrote reads as theirs. The commands say it too
  ([What "name not confirmed" means](../../team-admin/members/people.md#what-name-not-confirmed-means)).

## Mark work as urgent

This needs a Brigade server newer than 0.14.0.

- **Press `Not urgent`** beside `Urgency` on the open work item, or `u` on a card. The same again takes the mark off, and `z` takes
  back what you did last. With several chosen, `u` marks all of them, and takes the mark off when all have it.
- **The sign `! Urgent` stands wherever the work item does**: first among its tags on the board, and after its title on Home, on the
  roadmap and in a search. The history says who put the mark on or took it off, and when.
- **Show the urgent ones alone** with `Filter`, `Urgent`, or with `Shift+U`. The number beside it is how many there are. The filter is in the
  address and can be starred.
- **Nothing moves on the board or in a search.** Urgent work stands first in `Your work` on Home and under its roadmap item, there
  also when nobody has begun it.
- **What is done or dropped shows no mark**, and has it again when you reopen it. A roadmap item takes none: mark the work under it.
- Nobody is told. To reach somebody, write a comment that is for them.

## When it does not let you in

| What you see | What to do |
| --- | --- |
| the invitation has been used, or is over | run the command again: a link works once, and yours for 5 minutes |
| no team here knows this account yet | you signed in with another account than the first time, or never opened your own link: run `brigade board open` |
| this installation's person signs in with another account | sign in with that one, or add this one in the app |
| You are not in <team> any more | somebody took you out of the team, or the membership that let you in has ended: `Copy a line to send them` has the words to ask with |
| the server takes no personal Microsoft account | sign in with one from work or school, or with Google |

## When something goes wrong

- **What you are writing is kept in your browser** until it is sent, for 30 days at most: also when you close the tab. When the
  whole browser crashes, the last seconds of it can be lost. Open the same address in the same browser and it is there. Signing out deletes it, and nobody else who signs in there sees it.
- **When the board does not answer**, the page tries again by itself, and opens as soon as there is an answer.
- **"Something broke on our side"** has a time and a short reference in its last lines. Give both to whoever runs your server:
  they find it in the server's log by the reference.
