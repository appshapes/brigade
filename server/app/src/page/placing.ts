// Putting one work item before another, by mouse or by key: which places there are, and why there are none.

import type { RefObject } from "react";
import type { Item, Spot } from "../shapes.ts";
import type { Shown } from "../core/store.ts";
import { listName } from "./looks.tsx";
import { notByPlace, type View } from "../core/view.ts";

/** The place before the work item that has this index, and after the one above it. Both are said: one can be gone by then. */
export function spotAt(items: Item[], index: number): Spot | undefined {
  const [after, before] = [items[index - 1], items[index]];
  return after || before ? { ...(after && { after: after.id }), ...(before && { before: before.id }) } : undefined;
}

/**
 * Lets the click that ends a drag open nothing: `over` is true until that click is through. After Escape the button is still
 * down, and its click comes only when it is let go.
 */
export function holdClick(over: RefObject<boolean>, isDown: boolean): void {
  over.current = true;
  const free = () => {
    removeEventListener("pointerup", free);
    removeEventListener("pointercancel", free);
    setTimeout(() => (over.current = false));
  };
  if (!isDown) return free();
  addEventListener("pointerup", free);
  addEventListener("pointercancel", free);
}

/** Why no work item of a list can be put before another on this page, and whether the board's order would change that. */
export function whyNot(shown: Shown, view: View, list: string): { text: string; short: string; order: boolean } | undefined {
  const name = listName(shown, list);
  if (!shown.lists.some(({ key }) => key === list)) {
    const short = `The board has no list ${name} any more.`;
    return { text: `${short} Move this to another list, or bring that one back.`, short, order: false };
  }
  const by = notByPlace(shown, view, list);
  if (!by) return undefined;
  if (by === "finished") return { text: `Nothing is put before another in ${name}: in the board's order it shows the last changed first.`, short: "It shows the last changed first.", order: false };
  const order = by === "number" ? "the highest number" : "the last changed";
  const short = `This page shows ${order} first.`;
  return { text: `${short} One is put before another in the board's own order.`, short, order: true };
}
