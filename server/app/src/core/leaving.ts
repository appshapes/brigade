// That somebody pressed "Sign out" in this browser, until it is known what came of it. The server can sign them out and its answer be
// lost, or the tab be closed before it comes. What they wrote and did not send goes all the same: the next page that finds them signed
// out sees that they meant it, also when the app is opened again only later. When they turn out to be signed in still, it stays.

import { letGoOf } from "./kept.ts";

/** The account's id, by which the texts are kept too, and when it was pressed. Neither a name nor a text. */
const KEY = "brigade-leaving";
/** How long a press can be on its way. What is asked after that and answered says that it never arrived. */
export const ON_ITS_WAY = 60_000;

/** In the place of the time: they are signed out, and what they wrote goes. */
const IS_OUT = 0;

const parsed = (mark: string | null): { id: string; at: number } | undefined => {
  const [, at, id] = /^(\d+) (.+)$/.exec(mark ?? "") ?? [];
  return id === undefined ? undefined : { id, at: Number(at) };
};
const read = (): { id: string; at: number } | undefined => {
  try {
    return parsed(localStorage.getItem(KEY));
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

/**
 * Lets go of what this person wrote here and did not send: in the browser's storage, and on every page that hears of it.
 *
 * When the page is closed right now, the browser may do only the first of this, and the message, which goes another way, may be lost though
 * all of the rest is done. So the other pages are told by the storage too, before anything is deleted, and the mark goes last: for as long
 * as it is there, the next page that looks does the rest.
 */
export function isGone(id: string): void {
  try {
    localStorage.setItem(KEY, `${IS_OUT} ${id}`);
  } catch {
    // A full storage: there is the message.
  }
  letGoOf(id);
  const to = new BroadcastChannel("brigade-signed-out");
  to.postMessage(id);
  to.close();
  isSettled(id);
}

/**
 * Hears in the storage that somebody is signed out. `rest` does what the page that said so did not come to. Once the mark is gone that is
 * nothing: a tab that slept can hear of it only when they are signed in again, and what they have written since then is theirs to keep.
 */
export const onGone = (hears: (id: string, rest: () => void) => void): void =>
  addEventListener("storage", ({ key, newValue }) => {
    const left = key === KEY ? parsed(newValue) : undefined;
    if (left?.at !== IS_OUT) return;
    hears(left.id, () => {
      const now = read();
      if (now?.id !== left.id || now.at !== IS_OUT) return;
      letGoOf(left.id);
      isSettled(left.id);
    });
  });

/** The server said who is signed in here: `undefined` for nobody. `asked` is when it was asked. */
export function isHere(id: string | undefined, asked: number): void {
  const left = read();
  if (!left) return;
  // Somebody who was found signed out, and is back before all of it was done, was signed out all the same.
  if (left.id !== id || left.at === IS_OUT) isGone(left.id);
  else if (asked - left.at > ON_ITS_WAY) localStorage.removeItem(KEY);
}

/** The server refused a page of this person's, because nobody, or somebody else, is signed in here. */
export const isRefused = (id: string): void => void (read()?.id === id && isGone(id));
