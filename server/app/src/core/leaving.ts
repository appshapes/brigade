// That somebody pressed "Sign out" in this browser, until it is known what came of it. The server can sign them out and its answer be
// lost, or the tab be closed before it comes. What they wrote and did not send goes all the same: the next page that finds them signed
// out sees that they meant it, also when the app is opened again only later. When they turn out to be signed in still, it stays.

import { letGoOf } from "./kept.ts";

/** The account's id, by which the texts are kept too, and when it was pressed. Neither a name nor a text. */
const KEY = "brigade-leaving";
/** How long a press can be on its way. What is asked after that and answered says that it never arrived. */
export const ON_ITS_WAY = 60_000;

const read = (): { id: string; at: number } | undefined => {
  try {
    const [, at, id] = /^(\d+) (.+)$/.exec(localStorage.getItem(KEY) ?? "") ?? [];
    return id === undefined ? undefined : { id, at: Number(at) };
  } catch {
    return undefined;
  }
};

/** This person pressed it. */
export function leaves(id: string): void {
  try {
    localStorage.setItem(KEY, `${Date.now()} ${id}`);
  } catch {
    // A browser that takes nothing more has only the answer to go by.
  }
}

/** Nothing more comes of the press: they are signed out, or were told that they are not. */
export const isSettled = (id: string): void => void (read()?.id === id && localStorage.removeItem(KEY));

/** Whether a press is known whose end is not. */
export const isLeaving = (): boolean => read() !== undefined;

/** Lets go of what this person wrote here and did not send: in the browser's storage, and on every page that hears of it. */
export function isGone(id: string): void {
  isSettled(id);
  letGoOf(id);
  const to = new BroadcastChannel("brigade-signed-out");
  to.postMessage(id);
  to.close();
}

/** The server said who is signed in here: `undefined` for nobody. `asked` is when it was asked. */
export function isHere(id: string | undefined, asked: number): void {
  const left = read();
  if (!left) return;
  if (left.id !== id) isGone(left.id);
  else if (asked - left.at > ON_ITS_WAY) localStorage.removeItem(KEY);
}

/** The server refused a page of this person's, because nobody, or somebody else, is signed in here. */
export const isRefused = (id: string): void => void (read()?.id === id && isGone(id));
