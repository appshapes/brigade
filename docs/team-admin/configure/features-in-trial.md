# Try a new part of the app first

Some new parts of the board's app are in trial: the app has them, and shows them to nobody. An owner of the team turns one
on, for the whole team or for people they choose. A team that does nothing sees none of them. It needs a Brigade server from 0.75.0
on, and is done in the app and nowhere else: there is no command for it.

1. Open **People** in the app. **In trial**, at the foot of the page, has each part with a sentence that says what it shows. When no part is in trial,
   nothing stands there.
2. Press **Chosen people**, tick who is to have it, and press **Done**. You are ticked already the first time. Or press **Everybody**. A part that does something for the whole team, such as Trello, Jira or Files, has **Everybody** alone.
3. **Off** takes it away from everybody again. Nothing that is on the board is deleted.

A page that somebody has open follows when it is loaded again, or when they come back to it.

## What is in trial

| | |
| --- | --- |
| Timeline, from 0.75.0 on | A page that shows which work items were written on along a day, and who wrote what when you point at a mark ([The timeline](../../team-member/use/board-in-a-browser.md#the-timeline-in-trial)). |
| Trello, from 0.76.0 on | You bring a board of yours on Trello here, or a whole workspace from 0.78.0 on, with its cards, comments, people and files, and see before how it will look ([below](#a-board-from-trello)). It is there when whoever runs the server has given it an account at Trello, and only an owner of the team can look and bring. |
| Jira, from 0.78.0 on | You bring a space of yours in Jira here, or several, with their work items, comments and people, and see before how it will look ([below](#a-space-from-jira)). It is there when whoever runs the server has given it an account at Jira, and only an owner of the team can look and bring. A team follows Trello or Jira, and not both. |
| Files, from 0.77.0 on | Pictures and other files stand on a work item, and everybody in the team can add, open and remove them ([Files](../../team-member/use/board-in-a-browser.md#files-in-trial)). It has **Everybody** alone, and is there unless whoever runs the server turned files off. Have the members [update their plugin](../../team-member/update/README.md) to 0.77.0 first: a session on an older one sees no files, and may say that nothing was attached. |

The timeline shows what every member can read on the board already, in a new form. That form makes it easy to see at which hours something was written, so tell your team before you turn it on.

## A board from Trello

You see your board as it would stand here, one press brings it, and from then on what changes on Trello changes here. Brigade changes nothing on Trello until you [let it](#let-changes-go-to-trello).

1. Turn **Trello** on under **In trial**, for everybody.
2. Press **Bring it from Trello**. It is on Home while your board is empty, and on **Lists** always.
3. On Trello, add Brigade to your board by the address that you are shown, as you would a colleague. Where more teams than yours are on your Brigade server, the window also gives you a name. Make a list with that name on the board: it shows that the board is yours. An admin of the board has to make it, and you can archive it or remove it once your board shows up here. When the server was started again, it asks you for a new one, but not for a board that is here already.
4. Your board shows up by itself about ten seconds later, with who added Brigade. Press **See how it looks here**.

You see your cards in the lists they would stand in, who is who, and by name what would stay on Trello. You can say where a list goes and who somebody is.
Look at who is who before you go on. You can change it later on the page **Trello**, except for somebody who is not in the team yet: once you say who of the team they are, those two are one person for good, and the page says so. What was read is kept in the server's memory for a quarter of an hour after your last
look, and nowhere else. Nobody else in the team sees any of it yet.

5. Press **Bring it here**. The cards come into the lists that you were shown, also when somebody adds work to the board here meanwhile. When a list that they were to go to is gone, nothing comes, and you see how it would come now. The cards come by themselves. You can close the page: everybody in the team sees how many are here already, and a server that is started again in the middle goes on.

### A whole workspace

Brigade can bring all the boards of one Trello workspace at once. They come here as one board: lists of one name are one, and each card says which Trello board it is from.

1. On Trello, add Brigade to the workspace by the same address, as an ordinary member where Trello lets you choose. Where the window gives you a name, an admin of the workspace makes the list, on any board of it.
2. The workspace shows up by itself. Press **See how it looks here**. To take one board alone, press **Bring only one of them**.
3. Look at all of it, or at one board at a time. Where the boards have more than 10,000 open cards together, you say which of them come. One that is too large to be read, or that could not be read, is named with the reason.
4. Press **Bring it here**. The boards come one after the other.

- **Cards get new numbers,** because each board on Trello counts from 1. Searching for the number on the card finds it too.
- **A board that appears there later waits for you.** That is one that somebody makes, opens again or makes visible to the workspace. Home says so to every owner under **Waiting on you**, with its name and no more. On the page **Trello**, press **See how it looks here** and bring it, or **Leave it there**. You can still bring one that you left.
- **A closed board** stays on Trello. So does **a private one**, until somebody adds Brigade to that board itself. It is then offered in the window **Bring Trello here**, and not on Home.
- **Each board stands by itself** on the page **Trello**: how it is read, whether its files come, whether changes go there, and letting go. One that stops keeps none of the others. **Pause** has all of them wait, and each can go on by itself. **Let go of Trello…** asks which ones, and what you have brought stays here.
- **On some boards Brigade may only read.** To let changes go there, add Brigade to that board, or have an admin of it turn on "Workspace editing".
- **One team has one workspace.** To bring another, let go of all the boards of the first.

The board here has a filter **Trello board** as soon as work of two boards is on it.

**When it stops on its way,** the page **Trello** says why, and what has come stays. When Trello does not answer, the server tries again by itself. These need you:

| The page says | Do this |
| --- | --- |
| Brigade is not on that board on Trello any more | Add it there again, let go of the board here and bring it once more |
| Brigade was taken off that board and added again | Let go of the board here and bring it once more. Brigade asks because it can have been added for another team |
| The lists on the board here changed before the first card came | Let go of the board here and bring it once more. Nothing had come yet |
| That board is closed on Trello | Open it there again, or let go of it here |
| The rest of its cards have no room, or there is more on it than Brigade can read | Let go of it here |

**What comes** is what you were shown: the open cards with their comments, labels and people, each with the number it has on Trello where no work item has that number. Work that is made here is numbered from 10001 on afterwards ([why](../../team-member/use/work-items.md#work-that-comes-from-trello)). On Home, **What changed** has one line for the whole board, with who brought it and how many work items came. A card gets a line of its own from its first change on. Everybody in the team can read it, and so can their sessions.

**It stays in step.** A card that somebody adds, moves, changes, archives, deletes or comments on at Trello is so here within seconds, or within a minute where Trello cannot reach your Brigade server. The new name of a label and who is on the board come within the hour. A list that gets another name there keeps its name here: its cards go on coming to it, and they say what it is called on Trello. The page **Trello**, under **The team**, tells everybody:

- when Trello was read last, and when the last change came. While Trello does not answer, it says since when, and **Trello** in the side bar has an amber dot. Nobody has to do anything: what changed meanwhile comes with the first answer.
- **what was moved or changed here and not on Trello.** What you do here stays here, until an owner lets it go there. When something is changed on both sides, the later change holds, whichever comes here first, and of a title or a description both texts stand.
- **what came** last, with who did it.
- **what did not come**, card by card, with the reason, and how many cards were archived there before the board came.
- **who is who**: everybody on the board there by their name on Trello, and who that is here.

**When somebody is taken for the wrong person,** open the page **Trello** and choose the right one beside their name under **Who is who**, or **Not in the team**. You see first how many work items go along. Those are the ones that Trello gave to them, finished ones too. What somebody here gave to a person stays with that person. It is no news to anybody: each work item keeps its place, and says in its history that an owner of the team put it right. You can do it once every board that you brought is here, also while one is paused.

**Bring the archived cards too,** if you want your old work to be found here. They stay on Trello until you press **Bring them too…** on the page **Trello**, and you see first how many come. Each comes with its text and its comments, as work that has ended, and as done when it is marked complete on Trello or was in the list for finished work: the lists of open work stay as they are, and everybody in the team finds them by search and on the board under **Ended**. It cannot be undone, and they stay when you let go of the board. The page says how many are here while they come, a few each second, and you can close it. At most 5,000 archived cards of a board come, those that changed last. When your board here is filling up, fewer do, because 5,000 places are kept for new work.

An archived card ends its work item: as done when it is marked complete on Trello or stands in the list for finished work, and otherwise with no word of how. A deleted card ends it too, unless somebody worked on it here. What is written on an archived card comes when the card is open again.

A card that somebody marks as complete on Trello and leaves open ends nothing here. Its work item says **Complete on Trello**, and asks whether it is done here too.

### The files on its cards

They come too where your team has **Files** on, under **In trial**, as **Trello** is. Without it they stay on Trello, and a work item says how many its card has, with the way there.

- **Before you bring a board** you see how many files are on its open cards, how large they are together, and which stay on Trello and why. **Files come too** is on. Turn it off, and they stay there.
- **When a board is here already and you do nothing,** its files come a day after you, or another owner, first saw the notice. It stands on Home under **Waiting on you**, and on the page **Trello**, with how many files, on how many cards and when. **Bring them now** does not wait, and **Leave them on Trello** has none come. A session that reads the board for you does not begin the day.
- **When there are more than there is room for,** of one board or of several together, none comes until an owner presses **Bring what fits**. The cards that changed last come first. The last tenth of your team's room is left for what your people add.

They come one after the other, once the cards are here. A work item says that files are on their way, and which cannot come:

| It stays on Trello | |
| --- | --- |
| A file that is larger than your server takes | 25 MB, unless whoever runs the server set another size |
| One that Trello marks as harmful | |
| One by somebody who is not on that Trello board | It is counted and not named |
| One for which there is no room, or no more place on that work item | It comes by itself once there is. A file that you remove here takes its room for 30 days more |
| One of which Trello does not say how large it is | |
| One that Trello does not give | The server asks again for a day. Turn **Files come too** off and on, and it asks anew |

A file that somebody attaches there later follows like any other change, and **one that is removed there is removed here**, where you can put it back for 30 days. One that came from there and that you remove here stays on the card, does not come again, and the work item says that it is still there. An archived card brings no files. What came stays when the card is archived later, or when you let go of the board. A file that is taken off an archived card stays here too.
The switch on the page **Trello** ends all of it: what is here stays, and nothing of files comes any more, a removal neither. It reads **Files come too**, and **Files go both ways** where files [go to Trello](#let-changes-go-to-trello) too.

When somebody on Trello changes a text that you wrote here with pictures in it, their text has the pictures' names. The files stay on the work item.

**Links** on a card come as links, with or without **Files**. One that leads to another card of the board opens its work item here.

**Pause** has it wait, and **Go on** brings what changed meanwhile. Turning Trello off here does the same.

### Let changes go to Trello

On the page **Trello**, under **Changes made here stay here**, an owner of the team presses **Let them go to Trello…** and reads what that means. It is asked for each board by itself: with several, the window has a box for each, none of them ticked, and says who can read it there. From then on:

| Here | On its card |
| --- | --- |
| The title or the description changes | So does the card's |
| It gets another place in its list | The card stands behind the same card there, as far as its list there has it |
| It goes to another list | It goes to the list there whose cards come to that one. With several, the first |
| It is given to somebody, or to nobody | They are on the card, where they are on that board. Whoever else is on it stays |
| A tag is put on or taken off | So is the label of that name. A tag with no label there stays here |
| Somebody or their session comments | A comment of Brigade's that begins with their name |
| It ends as done | It is marked as complete and archived |
| It is dropped | It is archived. A mark as complete that it had is taken off |
| It is put off | Nothing |
| It is opened again | So is the card, in the list that goes with the one here |
| A file is added | It is on the card too, where you let files go: see below |

- **Everybody who can read that board on Trello reads it,** what coding sessions write among it. On a public board that is everybody.
- **A release that ends many work items archives as many cards.**
- What was changed before your yes stays as it is, and so does work that has no card, until somebody [puts it there](#put-new-work-on-trello). What was written before a card came onto this board from another does not go either.
- It goes within seconds, and later when Trello does not answer: nothing is lost, and what is there already does not go again.
- **What does not go says why,** at the work item and on the page **Trello**: no list there goes with the one here, whoever has it is not on that board, a text is too long for Trello or has what looks like a password in it, or the card has a text of which not all is here. Trello keeps what it has then. What Trello itself did not take is tried again by itself: as soon as somebody else changes that card there, when more is changed on its work item here, and once an hour. A file that it did not take waits a day.
- When somebody changes the title or the description there in the same moment, both texts stand here until somebody here says which it is to be. That one goes to the card.
- **Stop sending changes…** ends it at once. With several boards the button is **Choose the boards…**: untick the board there. What went to Trello stays there. When Brigade was taken off the board and you bring it back, you are asked anew.
- While the board is paused or closed on Trello, while Brigade may only read there, or while Trello is off for your team, changes wait. They go when it goes on. With Trello off, the page **Trello** is not there. To have nothing go after all, open **People**: at **Trello** under **In trial** it says which boards the changes wait for, and **Stop sending changes…** ends it. What waited stays here then, also once Trello is on again and after a new yes. Only a work item that gets its card after that new yes takes its text and its files along. Only when an owner of another team on your server lets that team's changes go there meanwhile, yours stay here until you are asked again.

**Files go too, where your team has Files on.** The window then says so, and everybody who can read that board on Trello can open them.

- **On a card that is there already, only what is added after an owner said yes to files goes**, and nothing from before. **A work item that gets its card later takes all its files along.** When your team let changes go before files could, or before you had **Files** on, none goes by that. The page **Trello** says then that what is added here stays here, and **Let files go there too** has it go. When you turn **Files** on for the team, the switch names each board that files go to from then on.
- **To stop it for one board,** turn **Files go both ways** off on the page **Trello**. With several boards the switch has the board's name. Nothing new goes or comes then, and what is on each side stays there.
- **What somebody removes here goes off the card too**, when it was put there from here, also with that switch off. Where Trello does not let go of it, the work item says that it is still on the card, and Brigade goes on trying. Put back while that switch is on, it is on the card again, and a text there that showed it does not show it any more. Once you stop sending changes or let go of the board, it stays on Trello whatever is removed here, and the window says how many files that is.
- **One that was put there from here and that somebody takes off its card is removed here**, where you can put it back for 30 days.
- **A file that is too large for Trello stays here,** and its work item says so: on a free workspace that is more than 10 MB. A file whose name looks like a password stays here as well.
- A text that shows a picture goes once the picture is there, and shows it there too. A text that went before is not sent again, but for the description of a new card, which goes once more when its pictures are there.

When your server's key may only read, or another team on it writes to that board already, the window says so. When Brigade loses its right to write there later, the page **Trello** says so and whom to ask, and the dot in the side bar turns red.

### Put new work on Trello

Once changes go to a board, work that is made here can get a card there:

- **All new work.** An owner of the team turns on **New work goes there too** on the page **Trello**, under **Changes made here go to …** (with several boards, a list there says to which one), and reads who will read it. Whoever adds something can still keep it here. A team has this on for one board: turning it on for another takes it from the first.
- **One work item.** Anybody says it while they add it, or later at its line **Trello**: **On Ferry app too**, or **Only here**. In a session it is `brigade work-item onto 10012 'Ferry app'`, or `none`, and `--onto` with `add`.

The server makes the card within seconds. It has the title, the description, whoever has the work where they are on that board, and the labels of its tags. Its files follow.

- It stands in the list there that goes with the one here. Where none does, it goes to the first list there, and the work item stays where it is here.
- **The work item gets the number of its card** where no other work has that number, and is found by the one that it had. On a second board, whose cards have other numbers here, it keeps its own.
- Only open work goes, and no roadmap item. Comments from before the card do not go; later ones do.
- **All its files go along, where files go to that board.** The card is there first, with a picture by its name in the text. Then the files go onto it, and the text shows its pictures there too, unless somebody on Trello changed it meanwhile. The text goes once for that: a picture that Trello takes only later stays in it by its name. Whoever puts a work item there in the app reads before that how many files go, and a session says it right after. Where files do not go to that board, the work item says that they are only here. A card that was made before your server had 0.78.0 keeps what it has.
- When it cannot go, the work item says why: **Not on Ferry app yet**. While the board is paused or closed, it waits.
- **When Trello's answer is lost,** the server first finds out what became of that card, and the next ones wait for that. It takes a minute or two, about ten when Trello answers everything but that, or as long as Trello does not answer at all, and what waits says so. Now and then nothing tells whether there is a card, also after your server lost what it had written down. Then the work item says that, and it gets no card before somebody says so. Look on the board: a card that is there comes here as a work item of its own, and you say **Only here** at this one. If there is none, press **Make a card**. That is asked in the app alone: `brigade work-item onto` does not answer it.
- **Whatever else keeps a work item from its card,** it says so after five minutes: **It has no card yet, and Brigade does not know why**, or that it waits, while Trello comes and goes. Look on the board, and press **Make a card** or say **Only here**, as above.
- When somebody moves the new card, gives it to somebody or labels it there at once, that comes here like any later change. When they take it to another board, the work item goes along where your team has that board here, and says that its card was moved away where not, or deleted when they took a whole list there. No second card is made.
- What somebody meant for the board before you let changes go there stays here. Say it again, and it goes.
- **Once the card is there, it stays there.** Turning the switch off, or **Only here**, does not take it back. End the work here, or delete the card on Trello.

### When something changes on Trello's side

**When Brigade is taken off your board on Trello,** or the board is moved to another workspace there, nothing more is read and everything here stays as it was. The dot in the side bar turns red, and you, as an owner of the team, are told over every page. Add Brigade to the board again, or move the board back, and press **Bring it back**.
It waits for your press, because whoever took Brigade off may have meant it. When Brigade was taken off, and more teams than yours are on the server, you show once more that the board is yours, by a list with the name that you are given. A board that is closed on Trello goes on by itself once somebody opens it there again.

**Who came with it** stands on **People** ([People who came with Trello](../members/people.md#people-who-came-with-trello)). They are not let in until you invite them.

**Let go of it** on the page **Trello**. Every work item stays, with its comments and its number, and each says that it is followed no more. That is no change of theirs: they keep their place in every order, and Home says it once, of the board. Nothing more comes from there. From then on nothing changes on Trello, and Brigade stays on your board there until somebody takes it off.
You can bring boards of one workspace at a time: let go of what is here before you bring one of another. When a card is being made at that moment and Trello does not say what became of it, you can let go all the same. You read before you press which work item can have a card there then. Whoever wants to put it on a board later is asked first whether it has one.
Turning Trello off here lets go of nothing. The work items stay as well, and a board that was on its way waits until you turn it on again. While it is off, what is changed here waits, and goes there once it is on again. To end that, press **Stop sending changes…**.


**Take the board back** by removing Brigade from it on Trello. Turning the part off here leaves Brigade on your board. It reads nothing of it then.

When nothing shows up for five minutes, your company may let only its own people onto its boards. Ask an admin of your Trello workspace to let Brigade in.

## A space from Jira

A *space* is what Jira called a project before. You see yours as it would stand here before one press brings it, and from then on your board follows it. Brigade changes nothing in Jira unless you [allow it later](#let-changes-go-to-jira).


You can bring a software space or a business space. A service space (Jira Service Management) cannot be brought: customers write in it, and some of its comments are for your company's own people alone. A product discovery space cannot be brought either. Brigade 0.78.0 let such a space in. One that is here from then is read no more. **Let go of it** on the page **Jira**: what came of it stays here.

1. Turn **Jira** on under **In trial**, for everybody.
2. Press **Bring it from Jira**. It is on Home while your board is empty, and on **Lists** always.
3. Type the space's key, the letters in front of each number: in FERRY-41, it is FERRY.
4. Let Brigade into the space in Jira, by the address that you are shown, as you would a colleague: **Space settings**, then **Access** or **People**. To bring the space, a role that can only read is enough. If everybody on your Jira can open the space, there is nothing to do.
5. Put the code that you are shown into the space's description or at the end of its name: **Space settings**, then **Details**. It shows that the space is yours. An admin of the space can do that, or one of the whole Jira. The code is good for an hour, and the page gives you another when it ends.
6. The space shows up by itself a few seconds later. You can take the code out again. Press **See how it looks here**.

While the code is not found, the page says the same of every key: that it found no code there. The key can be another, Brigade may not be let in yet, the code is in neither place, or the space is of a kind that cannot be brought. Brigade cannot tell you which, because nobody is to learn here which spaces your company has.

**On a Free site of Jira everybody can change every space.** The code shows there that somebody who uses that Jira put it in, and not that they look after the space. Jira does not tell Brigade which plan you have. So the page warns you wherever Brigade itself has the rights of an admin in the space. It needs none: on a paid plan, give it a role that can only read, or one that may change work items where changes are to go to Jira.

You see your work items in the lists they would stand in, and beside them what you can still say:

- **Who is who.** Choose who of the team somebody in Jira is. Of two people with one name, the page says which work they have. Programs, and people whose name Jira does not show, are not in the list. What they made comes, and what they have is nobody's here.
- **What ends in Jira.** For each status that ends work there, say whether it is done or dropped here.
- **What is different here,** line by line: what comes in another form, and what stays in Jira, with how many.
- **Copies that are here already,** where a script copied work items from that space onto your board before. This part shows only then, and the next section is about it.

What was read is kept in the server's memory for a quarter of an hour after your last look, and nowhere else. Nobody else in the team sees any of it yet.

7. Press **Bring it here**. The work items come into the lists that you were shown. You can close the page: everybody in the team sees how many are here already, and a server that is started again in the middle goes on.

**What comes, and what stays in Jira:**

| In Jira | Here |
| --- | --- |
| A work item that is open, a subtask too | A work item that keeps its key, such as FERRY-41. Its type is a tag. Work that is made here is numbered from 10001 on, or from a higher round number where the keys there come near it |
| One that is finished | It comes while its version is not out. With no version to wait for, it comes when it was finished in the last 14 days. What ended before stays in Jira until you [bring it too](#once-the-space-is-here) |
| A version | A release, with its work. An epic's name is then a tag on its work. The release's text says from which version it is, and for which day that is planned in Jira |
| An epic, in a space with no versions | A release, with its work, in the same way |
| A work item above the epics, such as an initiative | It stays in Jira |
| A work item or a comment that only some may read | It stays in Jira, and the page says how many there are. Where it says "up to", it can be fewer work items: for a while, Jira also counts those that were moved to another space |
| A comment by a program or by a closed account | It stays in Jira, and the page says how many there are |
| Colours, panels and layouts in a text | The text comes without them |
| What looks like a password in a text | It stays in Jira, and the page names the work item |
| Files | They come too, where your team has **Files** on ([below](#its-files)). Without it they stay in Jira, and a work item that has some says so, with a link |
| A picture in a text | It stands there by its name, and the file is among the files of the work item |
| Sprints, estimates, components and other fields | They stay in Jira |

#### Copies that are here already

A script that copies a space puts the key at the front of each title, as in "KEY-41: Ferry times are wrong". By that key Brigade finds the copy of a work item in Jira, and the two are one from the press on: none comes twice.

| On such a copy | After the press |
| --- | --- |
| Title, text, list and person | As in Jira. The title and the text from before stand in its history |
| Number, comments, and its place under a roadmap item | They stay. It is called by its key, and its number goes on finding it. A comment from Jira that is on it already does not come again |
| Tags | They stay, and Jira's are added. Only the tag `jira` goes |
| One that was finished in Jira | Where such work has left the lists by now, it ends here, as done or dropped. Only its title becomes Jira's, and its text stays. Where it has not, it follows Jira like the others |
| One that has ended here and goes on in Jira | It is open again |

Two kinds are not clear. Their work items stay in Jira, because as new ones they would be here twice:

- **The copy has another title than in Jira.** Tick it if it is the same work.
- **There is more than one copy.** End those that you do not need, or take the key off the front of their titles, and press **Look again**.

You can settle both later as well: the page **Jira** has them under **What did not come**, behind **See which…**. A copy without the key at the front of its title is not found, and its work item comes as a new one. Roadmap items that a script made from epics stay as they are, and your team can end them.

**A space that is very large is refused:** "This space is larger than Brigade can read in one go. Finished work counts too."

When the page says that Jira does not let Brigade in, or does not answer, it goes on asking by itself. Ask whoever runs your server when it stays so ([When something is wrong](../../project-owner/server/jira.md#when-something-is-wrong)).

### Several spaces

A team can have ten spaces here, all of the one Jira that your server works with. Each comes by itself: press **Bring another space…** on the page **Jira**, and do as for the first. Each needs a code of its own, and the one that you used before does not count.

- **All work is on one board.** Lists of one name are one. Each space is a project of its own.
- **The key says which work item is which.** Each space counts from 1, so there can be a FERRY-13 and a QUAY-13. The first space's work items keep their numbers here, and those of the next ones get others, which you see only where a work item is called by its number.
- **The board can be filtered by space,** once work of two is here.
- **The page Jira has a line for each,** with what did not come, its finished work, and **Bring it back…** where Brigade cannot open it any more. The others go on meanwhile. Whether files come, and [whether changes go to Jira](#let-changes-go-to-jira), you say for each.
- **Pause** stops all of them, and each can go on by itself. **Let go of Jira…** asks which ones.

**A work item that is moved to another of these spaces in Jira** stays the same work item here, with its comments. It gets its new key and goes into that space's project, and you find it by the old key too, in the app and from a session. Moved to a space that is not here, it ends, and says that it was moved, and not where to.

### Its files

They come where your team has **Files** on, under **In trial**, as **Jira** is. The switch **Files come too**, the day after the notice, the room and the size are as for [the files on Trello's cards](#the-files-on-its-cards), on the page **Jira**.

**These stay in Jira,** and the page and the work item say how many:

- a file that a program or a closed account attached;
- a file that a comment names which only some may read, when Brigade can read that comment. Jira does not say of a file who may read it, so Brigade goes by its name. Where two files of a work item have that name, both stay.

Of a comment that Brigade cannot read it knows nothing. A file that was put into such a comment Jira does not show to Brigade, and nobody here can count it. **A file that was on the work item first, and that such a comment only names, comes:** everybody who can see the space in Jira can open it there too. Jira does not say of a file whether it is harmful, and Brigade does not check it.

A new file comes some minutes after it was attached.

When a file that came from Jira is deleted there, or only some may read its comment now, it is removed here too. Brigade cannot always tell which of the two it was, so neither can be put back: **whoever deletes a file in Jira by mistake cannot get it back from here**, as they can with a file from Trello. The server deletes the file at once. Once everybody can read it there again, it comes again.

The same becomes of all files of a work item that is deleted in Jira, that gets a security level, or that Brigade cannot read there any more. Its texts stay here. One that was moved to another space keeps its files.

**All of this is so for work that is still on your board's lists.** Work that is finished in Jira and has left the lists is not read again, so its files stay here and your team can open them, also when somebody deletes or restricts them in Jira later. If such a file has to go, remove it from its work item here too. For 30 days anybody in your team can put it back.

While your team has the files off, or the space is paused, nothing goes from here.

What stays: the file's name in the board's files on every member's machine, where a plugin from before this version still shows it, a copy with whoever opened it, and the copies that the server's operator makes, for as long as they are kept.

What is added here stays here.

### Once the space is here

The page **Jira**, under **The team**, tells everybody in the team how many work items are from the space, **what did not come**, by its reason and with how many, and **who is who**. An owner of the team can do more there:

- **Put right who somebody is.** Choose the right person beside the name, or **Not in the team**. You see first how many work items go along.
- **Bring the finished work too,** with **Bring them too…**. You see first how many come. Each comes with its text and its comments, as work that has ended, and the lists of open work stay as they are. What stays in Jira of one of these, the work item itself says, and the page does not count it. Everybody finds it by search and on the board under **Ended**. It cannot be undone.
- **Pause** it, and **Go on** later.
- **Let go of it…** All work items stay here, with their comments and their keys, and nothing in Jira changes. Brigade reads nothing more in that space. It can still open it, until somebody takes that away in Jira.

**It stays in step.** What somebody adds, moves, changes or finishes in Jira is so here mostly within a minute, and so is a comment. A few things can take up to an hour, and longer in a very large space: a link between two work items, a work item that went to another space, and one that Brigade may not open any more. Once a day Brigade reads the whole space again, and a change that it did not recognise before comes then.

- **A version that is released in Jira comes out here,** and its finished work leaves the lists with it. In a space with no versions an epic that is done does the same. When Jira takes that back, the release is one to come here again. What was finished more than 14 days before stays ended. Home has one line for each of the two, and it stands for the work that only this changed.
- **Finished work with no version to wait for** leaves the lists 14 days after it was finished.
- **A work item that is deleted in Jira,** or that Brigade may not open any more, ends here, unless somebody worked on it here. Jira does not say which of the two it is.
- **What you do here stays here,** unless you [let it go to Jira](#let-changes-go-to-jira). The page lists what is otherwise here than there, under **Changed here and not in Jira**: work in another list, with another title or in another release. When somebody changes the same thing in Jira later, theirs holds. Of a title or a description both texts stand, until somebody here says which it is to be.
- **While Jira does not answer,** the page says since when. Nobody has to do anything: what changed meanwhile comes with the first answer.

**When somebody restricts a work item or a comment in Jira later,** nothing more of it comes, and a comment is taken off its work item here. The work item says that it is shown only to some people in Jira, or that it cannot be read there any more, and has the text that came until then. Finished work that has left the lists is not read again, so a comment on it stays here. **What came before cannot be taken back:** it is in the history, on the machine of every member.

**When Brigade cannot open the space any more,** the page says so and since when, and not why, because Jira does not say it. Everything here stays as it is, and can be worked on. Nothing goes on by itself, also when Brigade can open the space again, because whoever closed it may have meant it. Press **Bring it back…**: the window shows how to let Brigade in, and a new code for the space. What changed there meanwhile comes then. Or let go of the space here.

**When the page says that the space is not read any more,** whoever runs your server went back to an older version for a while, and the server lost how the space is read. Everything here stays as it is, and can be worked on. Press **Let go of it…**, and then bring the space again as at first, with a new code. Its work is recognised, and nothing comes twice. In the look you say once more where each list goes, and what is done and what is dropped in Jira.

### Let changes go to Jira

On the page **Jira**, under **Changes made here stay here**, an owner of the team presses **Let them go to Jira…**. Where the team has several spaces, each has its own line there, with **Let them go there…**. The window first looks whether Brigade may change work items in the space. Until it may, it gives you its address, for an admin of the space to let it, and goes on by itself. Then you read what your yes means, and say how work ends there. From then on:

| Here | In Jira |
| --- | --- |
| The title or the description changes | So does the work item's there |
| It goes to another list | It takes the step to the status that goes with the list, where there is such a step |
| It gets another place in its list | It stands behind the same work item there |
| It is given to somebody, or to nobody | So it is there, where Jira lets them have work in the space |
| A tag is put on or taken off | So is the label of that name, where the space has it already |
| Somebody or their session comments | A comment of Brigade's that begins with their name |
| It ends as done or is dropped | It goes to the status that you chose for that. For what is dropped you can choose none |
| It is put off | Nothing |
| It is opened again, and put into a list | It goes back to the status that goes with that list |

- **Everybody who can read the space in Jira reads it,** what coding sessions write among it. That can be your whole company.
- **Jira mails whoever watches a work item, reported it or has it,** at each change and each comment. Rules that somebody made in Jira can start too.
- What was changed before your yes stays as it is. Priority, dates, epics and versions stay as they are in Jira, and so do the lines under a description. Files that are added here stay here.
- It goes within seconds, and later when Jira does not answer: nothing is lost, and what is there already does not go again.
- **Jira can forbid a change,** or ask for something first. Then it stays here, and the work item and the page **Jira** say why: there is no step to that status, the step asks for a field, or Jira does not let that person have work in the space. Brigade never goes by way of another status, and never fills in a field. It tries again when somebody changes the work item in Jira, and by itself about once an hour.
- **When the status that you chose for ended work is deleted in Jira,** or ends no work there any more, what ends here stays as it is there. The work item says so, and the page **Jira** says "waits for a status". Choose another one there, and what waited goes by itself. A status that somebody made in Jira after you brought the space can be chosen for done work alone.
- A description goes only when all of the one in Jira could be shown here. Otherwise Jira keeps what it has, and the work item says so. A text with what looks like a password in it stays here too.
- When somebody changes the title or the description there in the same moment, both texts stand here until somebody here says which it is to be. That one goes to Jira.
- **Stop sending changes…** ends it at once. What went to Jira stays there.
- While the space is paused, while Brigade may only read there, or while Jira is off for your team, changes wait. They go when it goes on. To have nothing go after all, press **Stop sending changes…**: on the page **Jira**, or on **People** while Jira is off. When Brigade was taken out of the space and you bring it back, you are asked anew.

When your server's id may only read, the page says so: whoever runs the server [gives it another one](../../project-owner/server/jira.md#let-changes-go-to-jira).

### Put new work in Jira

Once changes go to a space, work that is made here can get a work item there:

- **All new work.** An owner of the team turns on **New work goes there too** on the page **Jira**, and reads who will read it. Whoever adds something can still keep it here. A team has this on for one space or board: turning it on for another takes it from the first.
- **One work item.** Anybody says it while they add it, or later at its line **Jira**: **In Ferry app too**, or **Only here**. In a session it is `brigade work-item onto 10012 'Ferry app'`, or `none`, and `--onto` with `add`.

**New work becomes** one type of work in Jira, which an owner chooses on the page. A type that needs a field that Brigade does not have cannot be chosen, and the list says which field it is.

- The server makes it within seconds, with the title and the description. Who has it, its tags and its status follow. Comments from before stay here, and so do its files.
- **It gets its key from Jira then,** and is found by the number that it had as well.
- **When Jira's answer is lost,** the server finds out what became of it. Now and then nothing tells. Then the work item says so, and no second one is made for it before somebody looked: one that is there comes here as a work item of its own, and you say **Only here** at this one. If there is none, press **Put it there**.
- **Once it is there, it stays there.** Turning the switch off, or **Only here**, does not take it back.


## Who has it

| | |
| --- | --- |
| Somebody who comes into the team later | Has it when it is on for everybody. They are not among the people you chose. |
| Somebody who leaves the team, or is removed | Is off the list, and is not chosen when they come back. When nobody is left on it, the part is off. |
| Two people you said are one | Have it when either of them was chosen. |
| The team gets another owner | The switches stay as they are, and the new owner sets them. |

Only you see who is chosen. Somebody who is not sees nothing of the part, but can hear of it from a teammate.

## What a switch is not

A switch decides what the app shows somebody. It protects nothing: a member reads and changes the same things on the board with a part on
and off ([security](../../security.md)). Files are the exception: while they are off, the server gives no file to anybody and takes none.

When a trial ends, the part is there for every team or is gone, and its switch goes. The changelog says which. After a move to
another server, set the switches again there ([Move the team to a server](../members/move-the-team.md)).
