// Where the side bar is: beside the page, or away until "Where to go" brings it over the page. In a narrow window it is always
// away; in a wide one when somebody hid it, which this browser keeps.

import { useSyncExternalStore } from "react";
import { own, ownIs } from "../core/own.ts";

export type Side = "beside" | "hidden" | "narrow";
const KEY = "brigade-side";
const narrow = matchMedia("(max-width: 760px)");
const listeners = new Set<() => void>();
let isHidden = own(KEY) === "hidden";

export const sideNow = (): Side => (narrow.matches ? "narrow" : isHidden ? "hidden" : "beside");

/** The style has one set of rules for a side bar that is away, whichever of the two it is, and goes by this alone. */
function show(): void {
  document.documentElement.toggleAttribute("data-side-away", sideNow() !== "beside");
}
// Before anything is drawn: a page that comes with it hidden never shows it.
show();

function changed(): void {
  show();
  for (const listener of listeners) listener();
}
narrow.addEventListener("change", changed);

/** Hides it, or has it stay for good. A narrow window has no room for it, and there this does nothing. */
export function turnSide(): void {
  if (narrow.matches) return;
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

/** Where a star is found: nobody who hid the side bar is sent to one that they do not see. */
export const whereStars = (side: Side): string => (side === "hidden" ? "in the side bar, which “Where to go” brings" : "in the side bar");
