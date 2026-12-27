// Every way in which something goes wrong and there is no board to show, each with its page. The app shows them (`page/wrong.tsx`),
// and so do the pages before the board (`main.ts`), which have their own for a sign-in and a link that came to nothing.
//
// The tone, for every one of them and for whatever is added: what happened comes first, in plain words; then what became of what the
// person had, above all of what they wrote; then one thing to do, and at most a second. Nobody who reads is to blame, and nothing
// jokes. No code and no word of the machine is the message: what whoever runs the server needs is small print, at the end.

import { ask, Failed, LOADS, sentence } from "../core/ask.ts";
import { copies, day, deeds as deedsOf, keptCard, made, tries, type Deed, type Mine, type Page } from "./parts.ts";

const NOTHING: Mine = { texts: [], isOnlyHere: false };
const has = ({ texts }: Mine): boolean => texts.length > 0;
/** The second thing to do, where somebody wrote something. */
const copy = (mine: Mine): Deed[] => (has(mine) ? [copies("Copy the text", mine.texts.join("\n\n"))] : []);
/** What happens to a text when its page is closed. */
const closing = (mine: Mine): string[] =>
  !has(mine) ? (mine.isSomebodys ? ["What was written in this browser and not sent is kept in it. Whoever wrote it has it back once the board opens."] : []) : [mine.isOnlyHere ? "This browser could not keep your text. Leave this page open, or copy it first." : "You can close this page. What you wrote is there when you open the board again."];

const toBoard = (): Deed => ["To the board", () => location.assign("/app/")];

/** The address leads to nothing, or to a team that the person is not in: the server does not say which. */
export const notThere = (): Page => ({
  title: "There is nothing at this address", draws: "gone",
  lead: "The link may have lost its end on the way, or it leads to a team that you are not in. Nothing of yours is gone.",
  body: [deedsOf(toBoard())],
});

/** Whoever was in a team, and is not any more. `who`: the account it is about, and `otherwise` what else they can do. */
export function removed(team: string | undefined, who: string | undefined, otherwise: Deed, mine = NOTHING): Page {
  const of = team ?? "this team";
  const line = `I am not in ${team ?? "the team"} any more. Is that right? If not, could you send me a new link?`;
  return {
    title: `You are not in ${of} any more`, draws: "outside", place: who, ...(who && { who: { name: who, says: who } }),
    lead: "Somebody in the team has taken you off it, or the membership that let you in has ended. What you put on its board stays there. We know this can come as a surprise; if it is a mistake, it is quickly undone.",
    body: [...keptCard(mine), deedsOf(copies("Copy a line to send them", line), otherwise)],
    small: [`“${line}”`, ...(has(mine) ? ["What you wrote here is deleted when you sign out. Copy it first, if you want it."] : [])],
  };
}

/** The browser refuses every cookie. `isByLink`: a link brought them, and it has left the address. */
export const noCookies = (isByLink = false): Page => ({
  title: "Your browser keeps no cookies for this page", draws: "gone",
  lead: `The board needs one to know that it is you, and nothing is wrong with your account. Allow cookies for this address in the browser’s settings, then ${isByLink ? "open your link once more" : "load the page again"}.`,
  body: isByLink ? [] : [deedsOf(["Load it again", () => location.reload()])],
});

/** Whoever is signed in and was in no team, as far as the server knows. */
export const inNoTeam = (signOut: () => unknown): Page => ({
  title: "You are in no team here yet", draws: "outside",
  lead: "Ask somebody in your team for a link. It works once, and lets you in with the account you are signed in with now.",
  body: [deedsOf(copies("Copy a line to send them", ASK), ["Sign out", signOut])], small: [`“${ASK}”`],
});
const ASK = "Could you send me a link to your team’s board?";

/** `signIn` leads to the sign-in and back to this page; in a new tab, when something here would be lost with this one. */
export const signedOut = (signIn: { href: string; isNewTab: boolean }, mine = NOTHING): Page => ({
  title: "You are signed out", draws: has(mine) ? "kept" : "gone",
  lead: `It has been a while, or you signed out somewhere else. Sign in, and you go on where you were${has(mine) ? ", in the middle of the sentence" : ""}.`,
  body: [...keptCard(mine), deedsOf(made("a", signIn.isNewTab ? "Sign in in a new tab" : "Sign in", { href: signIn.href, ...(signIn.isNewTab && { target: "_blank", rel: "noopener" }) }), ...copy(mine))],
  small: signIn.isNewTab ? ["Come back to this tab then: it goes on by itself, with everything that is on it."] : has(mine) ? [] : closing(mine),
});

/** The one who was here is not the one who is signed in now. */
export const anotherIsHere = (): Page => ({
  title: "Another account is signed in here now", draws: "outside",
  lead: "What was written here is shown to the person who wrote it alone. It waits for them in this browser.",
  body: [deedsOf(toBoard())],
});

/** What was asked for did not come. `asks` finds out whether there is an answer again, and `again` opens what was asked for. */
export function failed(error: Failed, { asks, again, mine = NOTHING }: { asks: (isAgain: boolean) => Promise<unknown>; again: () => unknown; mine?: Mine | undefined }): Page {
  const draws = has(mine) ? "kept" : "gone";
  const kept = keptCard(mine);
  if (error.retryable) {
    const isOffline = !navigator.onLine;
    const { line, now } = tries(asks, again, (seconds) => (isOffline ? "It opens by itself when you are back." : `We try again by ourselves, next in ${seconds} ${seconds === 1 ? "second" : "seconds"}.`));
    const body = [...kept, deedsOf(["Try now", now], ...copy(mine)), line];
    if (isOffline) {
      return { title: "You are offline", draws, lead: `This device has no connection just now, so the board cannot be opened. Everything on it is where you left it${has(mine) ? ", and what you wrote is safe" : ""}.`, body, small: closing(mine) };
    }
    return {
      title: "The board does not answer just now", draws, body, small: closing(mine),
      lead: has(mine)
        ? "It is being updated, or the connection is down. We know that is a nuisance in the middle of a sentence. The sentence is safe."
        : "It is being updated, or the connection is down. Everything on it is where you left it.",
    };
  }
  const safe = has(mine) ? "What you wrote is safe, and you do not have to write it again." : "Everything on the board is where you left it.";
  const body = [...kept, deedsOf(["Try again", again], ...copy(mine))];
  if (error.code !== "internal") return { title: "This page could not be opened", draws, lead: `${sentence(error)} ${safe}`, body, small: closing(mine) };
  return { title: "Something broke on our side", draws, lead: `It was nothing you did. ${safe}`, body, small: [...forWhoeverRuns("If it goes on", error.reference), ...closing(mine)] };
}

/** The page itself broke: what it is made of, and nothing on the board. */
export const stopped = (reference: Promise<string | undefined>, mine = NOTHING, again: () => unknown = () => location.reload()): Page => ({
  title: "This page has stopped", draws: has(mine) ? "kept" : "gone",
  lead: "The fault is ours. The board itself is well, and so is everything on it. Opening the page again mostly puts it right.",
  body: [...keptCard(mine), deedsOf(["Open it again", again], ...copy(mine))],
  small: [...forWhoeverRuns("If it stops again", reference), ...closing(mine)],
});

/** The time, and the reference once it is there. */
export function forWhoeverRuns(when: string, reference: string | undefined | Promise<string | undefined>): (Node | string)[][] {
  const by = made("span");
  void Promise.resolve(reference).then((is) => is && by.append(", ", made("span", is, { className: "ref" })));
  return [[`${when}, tell whoever looks after your server, with this: ${day(new Date().toISOString())}`, by, "."]];
}

/** Whether the server answers again, whatever it says. One that takes a request and says nothing does not, but a whole board takes
 * its time on a slow line: as long as when the page opens it. */
export const answers = <Name extends "me" | "board" | "providers" | "link">(request: Name, body: Parameters<typeof ask<Name>>[1]): Promise<unknown> =>
  ask(request, body, AbortSignal.timeout(request === "board" ? LOADS : 20_000)).catch((error: unknown) => {
    if (error instanceof Failed && error.retryable) throw error;
  });

/** Tells the server's log where in the script it was, and nothing of what was on the page. Gives the reference that it has there. */
export function told(error: unknown): Promise<string | undefined> {
  const { name = "", stack = "" } = error instanceof Error ? error : {};
  const [, app = "", place = ""] = /\/((?:app|door)-[0-9a-f]+)\.js:(\d+:\d+)/.exec(stack) ?? [];
  return ask("fault", { kind: name, place, app }).then(({ reference }) => reference, () => undefined);
}
