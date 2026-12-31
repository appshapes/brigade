# The Brigade Board in a browser

The front end of the board's web app (work item 591; the design is section 6 of
[the plan](../../.context/plans/brigade-board-web-app.md)). The Brigade server has it in its binary (work item 587,
[ADR 0063](../../docs/decisions/0063-serve-the-app-from-the-servers-own-binary.md)), as the files of `built/`: **after a change
of the sources run `make server-app` and commit what it writes.** CI builds them again and compares. For work on the page
there is a stand-in server here.

## Run it

Node 24 or later. From this directory:

```sh
npm ci --ignore-scripts
node standin/server.ts          # prints the address to open; --sessions 0 for a board on which nobody else works
npm run check                   # the types, the examples among them
npm test                        # everything on the stand-in, in each of three browsers with no window
node build.ts                   # writes built/; with --check it says whether built/ is what the sources make
```

The browser tests take Playwright's own browsers from its cache; `npx playwright-core install chromium
chromium-headless-shell firefox webkit` puts them there. `SHOTS=<directory> node --test test/look.test.ts` keeps a
picture of every page, light, dark and on a phone. `node test/speed.ts` measures how fast a board of 5,000 work items is, and
`CAP=1 node test/speed.ts` one of 20,000 as well, the most a board takes. No test holds a time, because a time is the machine's too:
`work.test.ts` holds what the page asks, draws and keeps for each act instead.
`node test/trello-size.ts` has the built server bring a made-up Trello board of about a thousand cards and says what that takes: time,
questions to Trello, memory and disk. Its first lines say how to make the board larger, busier, or end the server in the middle.

`npm test` runs every test in Chromium, Firefox and WebKit, one browser after the other; `BROWSERS=chromium npm test` is one run in
that one, as CI has it, and `npm test -- test/look.test.ts` one file. A file run by itself with `node --test` can open the first
browser that `BROWSERS` names and no other, because most files open one for all their tests. What a test reads in the tree that a
screen reader has is Chromium's on purpose, because no other browser gives it to a test. Playwright has no phone in Firefox, which gets a window of that width with taps.

A run is always at the same time and place, whatever machine it is on: `test/when.ts` names the zone, the language and the time, in
Node and in every browser. It is 02:30 on the first of January 2027 in UTC, and a test made with `inEachZone` runs in Los Angeles as
well, where that is still the evening of the year before. A test that writes or reads a day is made with it, and `dayWords` refuses
in any other. `ZONE=Asia/Tokyo npm test` is a whole run elsewhere; `TZ` does nothing, and WebKit on a Mac would not take it. A file
run by itself with `node --test` is there when it opens a page, except for Node's own language, which is the machine's; one that
opens none has the machine's time and place. On the built server the time is the machine's, because the server's is. The font is the
machine's too, and GitHub's Linux has wider letters than a Mac. So a test that measures a page is made with `withEachLetters` of
`test/letters.ts`: it runs with the machine's own letters and with wide ones, which are as wide on every machine, and it holds the form that
stands in both. Any other test that
runs a measure in the page by its name, or asks a locator for its box, fails and says so. A size that is read of a computed style is not
seen. A test that only asks where the pointer is to go takes `placeOf`.

On a Mac somebody works at, a change of desktop can move the pointer of a browser that has no window. `test/pointer.ts` holds every
test against that, and a test has nothing to do for it: where a step left the pointer it rests, the app hears of no other place, and a
key comes to the app only while the pointer is there. `STRAYS=841 npm test` moves it so many points aside just before every key that a
test presses and before every step of the pointer after the first, the letting go of a click aside, and every test passes all the same. A context that a test opens with
`newContext` has all of this from the start.

`make server-app-e2e` runs the app on the built server, and `BRIGADE_SERVER=<a release build> node test/open.ts <a board's
directory>` says how long it takes to open over a line of 58 ms.

The stand-in has made-up boards alone: `lighthouse`, the first, written by hand to read as a real team's, with two projects
(`standin/berths.ts`); `harbour`, about the size of our own, where the reader is a member; and `lantern`, with
5,000 work items, which the reader owns. Take pictures of the first. `--cap` adds `breakwater`, with 20,000. It takes any text but one with
`SECRET-SHAPED` in it, which it refuses as the server refuses a credential.

## What is where

| Path | What it is |
| --- | --- |
| `src/shapes.ts` | Every request and answer under `/app/api/`, as types. The server's half is held to them. |
| `examples/` | An example of each as JSON. `files.json` holds the change files that the board in them is folded from, so a test of `crates/brigade-server` can fold them and compare. |
| `src/core/` | What the app does, with nothing of the page in it: `store.ts` lays acts that are not answered yet over what the server said, `line.ts` keeps every tab live with one waiting request, `acts.ts` says what an act does and what undoes it, `view.ts` reads and writes the address, `several.ts` has what is chosen and what one deed is on all of it, `marks.ts` reads Markdown. |
| `src/page/` | The page, in React. `commands.tsx` has everything that can be done, once: the keys, the command menu and the page of keys read it. |
| `src/tokens.css`, `src/product.ts` | The look, and the product's name: each is written there and nowhere else. |
| `src/mark.css` | The product's mark, and which drawing of it goes where. The drawings are the logo's own files in [`brand/`](../../brand/README.md), which `build.ts` puts into the style, as it puts the tab's icon into the pages: there is no copy here ([Change the logo](../../docs/developer/change/logo.md)). |
| `src/door/` | The pages before the board: signing in, a link, and what a provider sent back. One script with no React in it, `main.ts`, and the marks and letters of the providers' buttons, whose sources `files/README.md` names (ADR 0077). |
| `standin/` | The stand-in server: `board.ts` a board in memory, `made.ts` the made-up ones, `projects.ts` its projects and their requirements, `decisions.ts` its questions and what was decided, `server.ts` the answers, and what a test can have go wrong. It answers the pages before the board too: `/app/sign-in` and `/app/join`. |
| `test/` | `node --test`. Three files run at once, and the tests of one file one after the other, so a file that grows long is split (work item 607). `app.test.ts`, `acts.test.ts`, `others.test.ts` and `texts.test.ts` share `chromium.ts`: a browser for the file and a session for each test. `projects.test.ts` tries what is of projects in each browser, and `deciding.test.ts` what is of questions and decisions. `side.test.ts` tries the side bar, hidden and brought back. `browser.ts` is what all tests of the page share, `when.ts` where and when they are, and `real.ts` starts the built server, with a stand-in for Google, for `server.test.ts`. |
| `built/` | What `build.ts` made and the server serves: the page, the script, the style, and the licences of the packages in the script. Never edited or merged by hand. |

## Rules

- **Nobody's text is read as HTML.** `marks.ts` makes a tree and `page/marks.tsx` makes elements of it; a link goes to
  `http` or `https` alone. Never use `dangerouslySetInnerHTML`.
- **The page loads nothing from another host.** The stand-in sends the server's Content-Security-Policy, and every test
  fails on a request that goes elsewhere or on a word in the browser's console.
- **The board's rules are the server's.** The app shows an act at once as `acts.ts` expects it, and takes the server's
  answer in its place. The limits come with the `board` answer and are written nowhere here.
- **A list's order is the server's text for each work item, `place`, compared as it is** (ADR 0064): with `<` or a plain
  `sort()`, never with `localeCompare`, which sorts otherwise in some languages. An act says beside which work items one
  goes, never which text it gets. Until the server has answered, `acts.ts` makes a text of its own that stands there.
- **What somebody wrote is never lost**: a refused text goes back to where it was written, two texts that disagree are
  both shown, and the page does not load itself anew over a draft. Drafts are in the browser's storage (`core/kept.ts`), under
  the account that wrote them, until they are sent, for 30 days at most (ADR 0079): nobody else who signs in there gets them, and signing out
  lets go of them in every tab.
- **Whatever goes wrong has its page**, and all of them are in `src/door/wrong.ts`, with their tone: what happened, what became of what the person
  had, one thing to do. A new way to fail gets a line there and one in `test/wrong.test.ts`. An error that nothing catches ends in
  `Unbroken` (`page/wrong.tsx`), never in an empty page. The oldest browsers are named once, in `build.ts`, and `src/first.css`
  hides the page for older ones by what these can do.
- **A page is one account's** (work item 613). The cookie is the whole browser's, so somebody else can sign in in another tab.
  Every request says whose page it is (`Brigade-Account`, the `id` that `me` gave), and the server refuses it once another
  account is signed in (ADR 0073). A page never changes from one account to another. The tabs of one account share a line
  (`core/line.ts`), those of two never do, and the channels for who signed in and who signed out name the account by its id.
  A page learns whose it is in `isNow` (`page/team.tsx`): what else belongs to one person hangs on it.
  A tab that shows `SignedOut` says nothing of the board anywhere, its title among it, does nothing on it, and comes back only
  with the board read again.
- **A title and a description keep themselves** (ADR 0067), and `page/keeping.ts` alone says when. A text is never written at
  each pause: every write is the whole text, in every member's folder. A draft goes only once the server has answered. A project's name is
  written in a window (`RenameProject`), and sent from there: until it is, the project's page says that it is not on the board.
- **A key acts on what somebody means** (`page/aim.ts`): the card with the focus, then the open work item while the focus is in it,
  then the card under the pointer, then the open work item. A card that somebody else's change slid under a pointer that rests is
  nobody's choice, and no key acts on it.
- **A question is answered over what its writer saw** (ADR 0071, `page/decision.tsx`). An act names in `over` the answers that
  stood when it was begun, or that its writer was stopped for or told of since: one that comes meanwhile is shown in the form, with
  what was written still there, and the next press on `Answer` sends nothing but goes to it, so that nobody settles what they did not
  look up to see. A question that
  decisions apart from each other settle takes no answer, and the form says so. Nothing is chosen beforehand, not even what is recommended. "Nobody said what is waited on" is an answer without `next`, and
  "nothing" is an empty one.
- **What is added is composed in one place** (`Add` in `page/over.tsx`). What was picked is kept with the text (`choose`), and
  so are the switch for another one and the ids of those added in a row, whose count is of what is on the board. With
  nothing written none of it is, and the next one begins anew. A
  refusal of an `add` is shown there while it is open, and by the page otherwise, never by both.
- **Several are chosen in the store, and never by what is drawn** (`core/several.ts`, `page/several.tsx`). A list draws the cards in sight
  alone, so the choice is held against `columns`, what the filters leave of the whole board, and what that has no more is let go. One deed on
  them is an act for each, laid over the page in one change (`actOnAll`), told of once and put back as one. Those that are refused are told of
  together and are chosen again. Only what can be done to one can be done to several, by the same picker; a key that has none does nothing then.
- **A message belongs to the page where it was caused.** One that a refusal left goes when the person goes to another page,
  unless it holds a text that is nowhere else (`goneTo` in `page/stores.ts`). An undo names what it touched and where that is.
- **Packages** are pinned exactly, with the lock file, and installed with no install scripts.

## The look

It is written once: the named values in `src/tokens.css`, which the app and the pages before the board (`src/door/`) both have.
Nothing else names a colour, a size or weight of type, a corner, a shadow or a time of its own, and no page says how it looks;
`test/rules.test.ts` holds both. To change the look, change a value there. To add one, say there what it is for.

- **Two planes.** `--ground` has the side bar; `--sheet` is the one page on it. What lies on the sheet is `--raised` (a card,
  a menu), what is let into it is `--sunk` (a column). Every colour is a pair, for light and for dark.
- **The side bar is beside the page or away** (work item 633), and `src/page/sidebar.ts` alone says which: away in a narrow window, and in a wide one
  where somebody hid it. The style has one set of rules for both, under `data-side-away`, so what is changed for the one is
  changed for the other. What brings it over the page, puts it away and keeps the focus is `useDrawer` in `src/page/shell.tsx`.
- **Colour says something.** Navy (`--act`) is the act of the page, what is chosen and the ring of the focus. Amber is a star,
  what is new, and a list that is under way. Green is finished. The rest is grey: `--text` and `--quiet` for words, `--faint`
  for signs alone. A person and a tag have a hue of their own, all at one lightness.
- **Type** is the machine's own, which adds nothing to the page's weight: 13 pixels, 12 for what stands beside, 14 for
  what is read at length, 20 for a title; and two weights.
- **Space** goes in steps of 4, a control is 28 pixels high, and 38 on a phone.
- **A control has no frame** where an icon or its place in a bar says what it is; the pointer shows its field. One button of a page is
  filled: its main act.
- **What can be changed where it stands** says so where there are several in rows, as on the lists' page: a pencil beside the
  name, always there, for a phone has no pointer. On a work item's own page the title and the description are text until they
  are clicked, tapped or `e` is typed.
- **Lines are hairlines**, and a shadow is only under what floats. What opens takes 120 ms, and what a key does takes none;
  a card that moves is drawn going there for 120 ms (`--moves`), and nothing waits for it;
  for whoever asks for less movement nothing moves.
- **Icons** are drawn here (`src/page/icons.tsx`): a grid of 16, a line of 1.5, round ends. Each stands beside its word, or its
  button has a name.
- **No control has the browser's own look.** A choice is made in a picker (`Pick` and `PickSome` in `src/page/dialog.tsx`):
  it opens at what was clicked, says what it changes and by which key it opens, and is typed into or walked by
  arrows. A digit takes a choice only where nobody would type one to find something (`digits`).
- **Nothing of another product is in it**: no icon, picture, wording, colour or code.

What is a person's own here is in their browser (`src/core/own.ts`), and the board has nothing of it: whether they hid the side bar, when they last looked at
Home, whether questions waited for the owner then, and which comments they have seen, as a mark of each with no text and no name.
It stays there when they sign out. Their stars are with the server, beside their sign-in (`src/core/stars.ts`, ADR 0072), and come
with `me`. A star is an address in the team: a work item's id, or a board's filters, which are the ids of people, the names of tags
and the words that were typed.

A team's own picture is with the server too, beside the team (`src/core/pictures.ts`, `src/page/picture.tsx`, ADR 0119). It comes with `me`, to a page that says by a hash which ones it has:
at first that of the team that opens, and the others once the board is there. The page makes the small square itself, and the server takes no other. `switches.pictures` of the stand-in gives a team one.

The features in trial (ADR 0120) are the server's list, `TRIALS` in `server/crates/brigade-core/src/trials.rs`. `me` says which are on for whoever looks, `trialOf` in `src/core/trials.ts` answers it to a page, and the
owner's switches are `src/page/trials.tsx`. To end a trial, take the feature out of that list, out of `TrialName` in `src/shapes.ts`, `examples/trials.json` and the stand-in: the
compilers name what is left. `switches.trials` of the stand-in turns one on.

The timeline is one of them (ADR 0121): `src/core/timeline.ts` has the days, the rows and the marks, `src/page/timeline.tsx` the page. It asks `written` for the entries between two moments, which are the reader's own day. A mark opens its
work item with `seekEntry`, and `Story` finds the entry by its time and whoever wrote it. `test/written.ts` puts entries at the times that a test says.

The look at a Trello board is another (ADR 0123): `src/core/look.ts` has the words for what does not come, who is who and where a list can go, `src/page/look.tsx` the page. It asks `look` with what was chosen so far, and gets a
whole board and what stands beside it. The board is drawn by the parts of the board's page, with nothing on it to press. The stand-in offers it when `switches.look` names one of the boards of `standin/look.ts`; those come from
`examples/look.json`, which the server's own test writes.

What is said once is with the server too, once it is put away (`src/core/once.ts`, ADR 0078): the welcome to a team, and the three
things that make the app quick. When one of the three is due is counted in the browser, at the third time of the long way and one a day.
The stand-in takes whoever reads for somebody who was here before; `isFirst` of its switches makes it their first time.

## How work stands

The app shows a work item by `stands`, which the server counts (ADR 0068), and never by `state`, which is what somebody said of
it. `src/core/view.ts` has the few questions that a page asks: `hasEnded`, `isWork` (it is on the lists), `countsOf` with
`inWords`, `waitsOf` (what still holds) and `isLost` (what it waited on was dropped). An act of this tab is on the page before the
server has answered, so `standsOf` counts that one item by the server's rule, and what is under it when it is a roadmap item. The others whose
standing an act on a list changes come with the server's next answer. `roadmapOf` says in which part of the roadmap an item stands. The word "finished" is for the
list of that kind alone, never for a count.

## Projects

A project's page is read whole, as an open work item is: `src/core/reader.ts` reads both, and again when the board says that one
changed. `src/core/project.ts` lays the acts that are not answered yet over it, and `src/core/named.ts` says which project a requirement
belongs to, because an act names the requirement alone. How a requirement `reads` is the server's to say, and so is what an act leaves to be answered
(`to_say`). What changed since a day is a request of its own, `project-since`, read again when the project's row or a work item of
its changes; `src/core/changed.ts` has its words, and its days, which are the reader's own while the server's are those of UTC. The notes of a release are one too, `release`: the
project says only `has_notes`, and they are read when the release is opened, and again with its project. What was said
for a release that is out is answered with a mark that names the same release: any other leaves the question. A team that never made a project has no `projects` in its answer, and the app shows it no trace of any of this but
the command that adds the first one: `test/projects.test.ts` holds that.

## What the server places

- `/app/sign-in`: the page that a browser with no session is led to, with the address to come back to. The app links to
  it and has none of its own. It adds another account too. `/app/join`: the page of an invitation's link. Both are plain
  pages of the server's (`crates/brigade-server/src/app/pages/`).
- The built files under `/app/`: `index.html` for every other path, with `no-store`; the script and the style, whose names
  change with their content, for as long as a browser likes; and `licences.txt`.
- `app` in the answers of `board` and `changes`: the name of the build it serves, which the page has in its
  `<meta name="brigade-app">`. A page whose build is another loads itself anew.
