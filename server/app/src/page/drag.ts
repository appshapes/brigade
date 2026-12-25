// Drags a row of a list to another place in it.

import type { PointerEvent } from "react";

/** A press that moves less than this is a click. */
const MOVED = 4;

/**
 * Follows a press on a row until it ends, and says before which other row it was let go, or that it is the last. Escape takes it
 * back. The list can change meanwhile, by anybody: a row that is in it no more is dragged no further.
 */
export function dragRow(event: PointerEvent, done: (before: HTMLElement | undefined) => void): void {
  if (event.button !== 0) return;
  const row = (event.target as HTMLElement).closest("li")!;
  const list = row.parentElement!;
  const others = () => ([...list.children] as HTMLElement[]).filter((other) => other !== row);
  let before: HTMLElement | undefined;
  let isDragged = false;
  const y = event.clientY;
  const move = (event: globalThis.PointerEvent) => {
    if (!row.isConnected) return end(event);
    if (!isDragged && Math.abs(event.clientY - y) < MOVED) return;
    isDragged = true;
    row.classList.add("dragged");
    row.style.transform = `translateY(${event.clientY - y}px)`;
    before = others().find((other) => {
      const { top, height } = other.getBoundingClientRect();
      return event.clientY < top + height / 2;
    });
    for (const other of others()) other.toggleAttribute("data-before", other === before);
  };
  const end = (event: Event) => {
    // Where it was let go is asked of the rows as they are now.
    if (isDragged && row.isConnected && event.type === "pointerup") move(event as globalThis.PointerEvent);
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", end);
    removeEventListener("pointercancel", end);
    removeEventListener("keydown", escape, true);
    row.classList.remove("dragged");
    row.style.transform = "";
    for (const other of others()) other.removeAttribute("data-before");
    if (!isDragged || !row.isConnected || event.type !== "pointerup") return;
    // The browser makes a click of it where the row was let go over itself.
    const none = (event: Event) => (event.preventDefault(), event.stopPropagation());
    addEventListener("click", none, { capture: true, once: true });
    setTimeout(() => removeEventListener("click", none, { capture: true }));
    done(before);
  };
  const escape = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    end(event);
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", end);
  addEventListener("pointercancel", end);
  addEventListener("keydown", escape, true);
}
