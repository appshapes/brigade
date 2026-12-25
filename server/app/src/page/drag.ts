// Drags a row of a list to another place in it, by all of the row.

import { useEffect, useLayoutEffect, useRef, type MouseEvent, type PointerEvent } from "react";
import { holdClick } from "./placing.ts";

/** A press that moves less than this is a click. */
const MOVED = 4;

interface Dragged {
  /** The id by which a row goes now: a new one gets its own while it is held. */
  now(id: string): string;
  /** The row was let go before that other one, or as the last of them. */
  done(id: string, before: string | undefined): void;
}

/** A star has its own address, for more than one can be of a work item. */
const idOf = (row: HTMLElement): string => row.dataset.star ?? row.querySelector<HTMLElement>("[data-id]")!.dataset.id!;

/**
 * Follows a press on a row of `list` until it ends. The list can change meanwhile, by anybody, and what is marked is always
 * where the row goes; one that is in the list no more is dragged no further. A finger scrolls the page, and drags by the handle
 * alone. Escape takes it back.
 */
export function useDragRow({ now, done }: Dragged): { start(event: PointerEvent): void; onClickCapture(event: MouseEvent): void } {
  const latest = useRef({ now, done });
  latest.current = { now, done };
  const over = useRef(false);
  /** While a row is held: where it goes now, and what lets go of it. */
  const held = useRef<{ aim(): void; end(): void }>(undefined);
  useLayoutEffect(() => held.current?.aim());
  useEffect(() => () => held.current?.end(), []);

  const start = (event: PointerEvent) => {
    const on = event.target as HTMLElement;
    const isHandle = !!on.closest(".handle");
    if (event.button !== 0 || on.closest("button") || event.metaKey || event.ctrlKey || event.shiftKey || (event.pointerType === "touch" && !isHandle)) return;
    if (isHandle) event.preventDefault();
    const list = on.closest("li")!.parentElement!;
    const [x, y] = [event.clientX, event.clientY];
    const rows = () => [...list.children] as HTMLElement[];
    const first = idOf(on.closest("li")!);
    const own = () => rows().find((row) => idOf(row) === latest.current.now(first));
    const from = own()!.getBoundingClientRect().top;
    let at = y;
    let isHeld = false;
    let before: string | undefined;
    const clear = () => {
      for (const row of rows()) {
        row.classList.remove("dragged");
        row.style.transform = "";
        row.removeAttribute("data-before");
      }
    };
    const aim = () => {
      if (!isHeld) return;
      clear();
      const row = own();
      if (!row) return end();
      row.classList.add("dragged");
      // It stays at the pointer, whatever scrolls or goes from above it.
      row.style.transform = `translateY(${from + at - y - row.getBoundingClientRect().top}px)`;
      const next = rows().find((other) => {
        const { top, height } = other.getBoundingClientRect();
        return other !== row && at < top + height / 2;
      });
      next?.setAttribute("data-before", "");
      before = next && idOf(next);
    };
    const move = (event: globalThis.PointerEvent) => {
      at = event.clientY;
      isHeld ||= Math.hypot(event.clientX - x, at - y) >= MOVED;
      aim();
    };
    const end = (drop = false, isDown = false) => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      removeEventListener("pointercancel", cancel);
      removeEventListener("keydown", escape, true);
      removeEventListener("scroll", aim, true);
      held.current = undefined;
      clear();
      if (!isHeld) return;
      holdClick(over, isDown);
      if (drop && own()) latest.current.done(latest.current.now(first), before);
    };
    const up = () => end(true);
    const cancel = () => end();
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || !isHeld) return;
      event.preventDefault();
      event.stopPropagation();
      end(false, true);
    };
    held.current?.end();
    held.current = { aim, end };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
    addEventListener("pointercancel", cancel);
    addEventListener("keydown", escape, true);
    addEventListener("scroll", aim, true);
  };
  return { start, onClickCapture: (event) => over.current && (event.preventDefault(), event.stopPropagation()) };
}
