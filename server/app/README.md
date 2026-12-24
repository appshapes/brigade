# The Brigade Board in a browser

The front end of the board's web app (work item 591; the design is section 6 of
[the plan](../../.context/plans/brigade-board-web-app.md)). It runs against a stand-in server that is part of it.
**Nothing of it is in a release yet**: no `make` target, no step of CI and no part of the server binary reads this
directory. Items 6 and 7 of the plan do that.

## Run it

Node 24 or later. From this directory:

```sh
npm ci --ignore-scripts
node standin/server.ts          # prints the address to open; --sessions 0 for a board on which nobody else works
npm run check                   # the types, the examples among them
npm test                        # everything, in browsers with no window
```

The browser tests take Playwright's own browsers from its cache; `npx playwright-core install chromium
chromium-headless-shell firefox webkit` puts them there. `SHOTS=<directory> node --test test/look.test.ts` keeps a
picture of every page, light, dark and on a phone. `CAP=1 node --test test/speed.test.ts` also measures a board of 20,000
work items, the most a board takes. `node build.ts <directory>` writes the three files a server serves.

The stand-in has made-up boards alone: `harbour`, about the size of our own, where the reader is a member; and `lantern`, with
5,000 work items, which the reader owns. `--cap` adds `breakwater`, with 20,000. It takes any text but one with
`SECRET-SHAPED` in it, which it refuses as the server refuses a credential.

## What is where

| Path | What it is |
| --- | --- |
| `src/shapes.ts` | Every request and answer under `/app/api/`, as types. The server's half is held to them. |
| `examples/` | An example of each as JSON. `files.json` holds the change files that the board in them is folded from, so a test of `crates/brigade-board` can fold them and compare. |
| `src/core/` | What the app does, with nothing of the page in it: `store.ts` lays acts that are not answered yet over what the server said, `line.ts` keeps every tab live with one waiting request, `acts.ts` says what an act does and what undoes it, `view.ts` reads and writes the address, `marks.ts` reads Markdown. |
| `src/page/` | The page, in React. `commands.tsx` has everything that can be done, once: the keys, the command menu and the page of keys read it. |
| `standin/` | The stand-in server: `board.ts` a board in memory, `made.ts` the made-up ones, `server.ts` the answers, and what a test can have go wrong. |
| `test/` | `node --test`. `browser.ts` is what the tests of the page share. |

## Rules

- **Nobody's text is read as HTML.** `marks.ts` makes a tree and `page/marks.tsx` makes elements of it; a link goes to
  `http` or `https` alone. Never use `dangerouslySetInnerHTML`.
- **The page loads nothing from another host.** The stand-in sends the server's Content-Security-Policy, and every test
  fails on a request that goes elsewhere or on a word in the browser's console.
- **The board's rules are the server's.** The app shows an act at once as `acts.ts` expects it, and takes the server's
  answer in its place. The limits come with the `board` answer and are written nowhere here.
- **What somebody wrote is never lost**: a refused text goes back to where it was written, two texts that disagree are
  both shown, and the page does not load itself anew over a draft. Drafts are in the tab's own storage too, under the
  account that wrote them: nobody else who signs in there gets them, and signing out lets go of them in every tab.
- **Packages** are pinned exactly, with the lock file, and installed with no install scripts.

## What the server has to place

- `/app/sign-in`: the page that a browser with no session is led to. The app links to it and has none of its own.
- `/app/join`: the page of an invitation's link.
- The three built files under `/app/`: `index.html` for every other path, with `no-store`; the script and the style, whose
  names change with their content, for as long as a browser likes.
- `app` in the answers of `board` and `changes`: the name of the build it serves, which the page has in its
  `<meta name="brigade-app">`. A page whose build is another loads itself anew.
