# 0077. Draw the providers' buttons by their rules, from our own server

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

People come to the board through a page before it: a sign-in, or a link that a member sent them. It had plain text buttons, "Continue with Google", and a look of its own. Google and Microsoft each publish how a button that signs somebody in with them has to look: its mark, colours, words, type and space. Both offer a script or a picture from their own servers, which would tell them of everybody who only opens the page, and the app loads nothing from another host (ADR 0063).

## Decision

1. **The buttons are the providers' own by their published rules**: the mark, the colours in light and in dark, and the words, "Sign in with Google" and "Sign in with Microsoft".
2. **Everything of them is served by the Brigade server.** The marks are taken from the files the providers publish and never redrawn or recoloured. No provider hears of anybody before that person presses its button, and a test holds it.
3. **Google's type is served, Microsoft's is named.** Google Sans is under the SIL Open Font License, so the server has a cut of it that holds the letters of the button's words, with its licence in `licences.txt`, and uses it for nothing else. Segoe UI may not be served: a machine that has it shows it, and another shows its own type.
4. **Both are as wide as the words above them and 44 high**, with the mark and the type in proportion. The rules are drawn at 40 (Google) and 41 (Microsoft); 44 is what a thumb needs. The two have one corner, that of our own controls, so that neither looks like the one to choose.
5. **Only what the server has is there**, and with one provider nothing on the page reads as a choice. A server whose Microsoft takes no personal account says so under the button.
6. **One page answers for all of it**: the sign-in, a link, and whatever a provider sent back. It has the look of the app, from the same named values (`server/app/src/tokens.css`), and no React.
7. **A sign-in that came to nothing can be tried again on the page that says so.** The server leaves the invitation it was for in the sealed cookie until that ends by itself, 10 minutes after the sign-in began, and takes out all that a provider could answer to. The page names whose invitation it is. A member's own link and an account that was to be added are not kept: the next person at that browser would go on as the one who left, so they are asked for anew.
8. **A link says whether it was used or is over**, for 30 days after its end. The server keeps its hash and that one word.

## Alternatives considered

- **The providers' own scripts or pictures.** They are always up to date, and each is asked of the provider's server by whoever opens the page.
- **Our own buttons with the marks in them.** Google's rules allow no other colours, and a button that looks like neither is trusted less.
- **The system's type on both.** The rules name a type. The cut of Google's is 2 KB.
- **Send the browser back to the invitation's own address, with the link in it.** The server would have to write the secret into an answer's header, which proxies may log, and nothing it sends has one today.
- **Keep the cookie for longer.** Whoever comes back after 10 minutes opens the link in their mail once more.
- **"Used or over" in one sentence, as before.** Whoever was let in by a link needs no new one, and whoever was not does.

## Evidence

- Google's branding guidelines for sign-in and Microsoft's for applications, both read on 2026-12-25. The files and where each came from are in [`server/app/src/door/files/README.md`](../../server/app/src/door/files/README.md).

## Consequences

- The providers change their rules now and then, and nobody tells us. Whoever changes these pages reads the two again.
- Other words on Google's button need another cut of its type.
- The policy of the app's pages lets pictures and type from the server itself in, where it let in neither.

## References

Work item 618. [Let people sign in to the board](../project-owner/server/sign-in.md). [Security, section 23](../security.md#23-the-board-in-a-browser).
