// Where the side bar is: beside the page, or away until "Where to go" brings it over the page. In a narrow window it is always
// away; in a wide one when somebody hid it, which this browser keeps.

import { useSyncExternalStore } from "react";
import { own, ownIs } from "../core/own.ts";

export type Side = "beside" | "hidden" | "narrow";
const KEY = "brigade-side";
const narrow = matchMedia("(max-width: 760px)");
const paper = matchMedia("print");
const listeners = new Set<() => void>();
let isHidden = own(KEY) === "hidden";
let isNarrow = narrow.matches;

export const sideNow = (): Side => (isNarrow ? "narrow" : isHidden ? "hidden" : "beside");

/** The style has one set of rules for a side bar that is away, whichever of the two it is, and goes by this alone. */
function show(): void {
  const side = sideNow();
  if (side === "beside") delete document.documentElement.dataset.sideAway;
  else document.documentElement.dataset.sideAway = side;
}
// Before anything is drawn: a page that comes with it hidden never shows it.
show();

function changed(): void {
  show();
  for (const listener of listeners) listener();
}
function measured(): void {
  // While a page is printed the paper is what is narrow, and the style alone sees to that. The window is looked at again after it.
  if (paper.matches || isNarrow === narrow.matches) return;
  isNarrow = narrow.matches;
  changed();
}
narrow.addEventListener("change", measured);
paper.addEventListener("change", measured);

/** Hides it, or has it stay for good. A narrow window has no room for it, and there this does nothing. */
export function turnSide(): void {
  if (isNarrow) return;
  isHidden = !isHidden;
  ownIs(KEY, isHidden ? "hidden" : "beside");
  changed();
}

export function useSide(): Side {
  return useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, sideNow);
}

let over: (() => void) | undefined;
/** Says how one that is over the page goes away, for as long as it is there. */
export function sideIsOver(leave: () => void): () => void {
  over = leave;
  return () => void (over = undefined);
}
/** Somebody chose a command that they came to from there: what it does is on the page, or opens over that. Nothing while none is over the page. */
export const leaveSide = (): void => over?.();

/** Where a star is found: nobody who hid the side bar is sent to one that they do not see. */
export const whereStars = (side: Side): string => (side === "hidden" ? "in the side bar, which “Where to go” brings" : "in the side bar");
