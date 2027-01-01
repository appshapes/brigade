// Which work item a key acts on, and the way from row to row on the pages that have rows.

import { type KeyboardEvent, type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import { useShown, useTeam } from "./team.tsx";
import { useWhere } from "./ui.tsx";

/** A row says which work item it is of with `data-row`, where more is in it than the link that has the id. */
const idOn = (element: Element | null | undefined): string | undefined =>
  element?.closest<HTMLElement>("[data-id]")?.dataset.id ?? element?.closest<HTMLElement>("[data-row]")?.dataset.row;

/** Behind an open work item that stands alone a page is there and unseen: no key is for what is on it, and nothing is drawn of it. */
export const isInSight = (element: Element | null | undefined): boolean => !!element && getComputedStyle(element).visibility !== "hidden";

interface Pointer {
  x: number;
  y: number;
  /** The card that somebody pointed at: it was under the pointer when that last moved, or when they last scrolled. */
  id: string | undefined;
  /** A key has acted on it since. */
  had: boolean;
  /** What had the focus then, if anything, did not show it. */
  leads: boolean;
  page: string;
}
let pointer: Pointer | undefined;
/** The one on the page that has the focus and shows it, or had it when somebody else took it away. Home has one in several places. */
let held: { id: string; at: Element; page: string } | undefined;
let scrolls = 0;

const under = (x: number, y: number): string | undefined => {
  const at = document.elementFromPoint(x, y);
  return at?.closest("#main") && !at.closest(".beside") ? idOn(at) : undefined;
};
/** The page alone: the work item that is open is not another page. */
const pageAt = (): string => location.pathname.split("/").slice(0, 4).join("/");
const isThere = (id: string): boolean => document.querySelector(`#main :is([data-id="${CSS.escape(id)}"], [data-row="${CSS.escape(id)}"]):not(.beside *)`) !== null;
const isOver = (): boolean => document.querySelector("dialog[open]") !== null;
const hold = (on: Element | null): void => {
  const id = on?.matches("#main :focus-visible:not(.beside *)") ? idOn(on) : undefined;
  held = id === undefined ? undefined : { id, at: on!, page: pageAt() + location.search };
};
/** What had the focus is gone, and the person has not gone on from it, to another filter for one. */
const isLost = (): boolean => held !== undefined && held.page === pageAt() + location.search && idOn(document.activeElement) !== held.id && !held.at.isConnected;

/** Keeps in mind which card somebody points at, for `aimed`. A finger points at nothing before it touches. */
export function useAim(beside: string | undefined): void {
  const { store } = useTeam();
  const shown = useShown();
  // Who opens another one, or puts it away, has gone on. One that gets its id from the server is the same one.
  const was = useRef(beside);
  useEffect(() => {
    if (isLost() && (was.current === undefined || store.now(was.current) !== beside)) {
      held = undefined;
      // The pointer has not moved for that.
      if (pointer) pointer.id = undefined;
    }
    was.current = beside;
  }, [beside]);
  // What the person did themselves took nothing away from them, nor did the server, which gave a new one its id.
  useEffect(() => {
    if (held && isLost() && (store.now(held.id) !== held.id || store.isSending(held.id))) held = undefined;
  }, [shown]);
  useLayoutEffect(() => {
    const at = (x: number, y: number) => {
      if (isLost()) held = undefined;
      pointer = { x, y, id: under(x, y), had: false, leads: !document.activeElement?.matches(":focus-visible"), page: pageAt() };
    };
    let rests: { x: number; y: number } | undefined;
    const to = ({ type, clientX, clientY, pointerType, buttons }: PointerEvent) => {
      // Safari tells of a move, to the same place, when the page has scrolled under a pointer that rests.
      if (type === "pointermove" && rests?.x === clientX && rests.y === clientY) return;
      rests = { x: clientX, y: clientY };
      if (pointerType === "touch" || buttons !== 0) pointer = undefined;
      else at(clientX, clientY);
    };
    // Who held one that somebody else took away meanwhile lets go over another, and has not pointed at that.
    let pressed: string | undefined;
    const down = ({ clientX, clientY }: PointerEvent) => {
      pressed = under(clientX, clientY);
      if (!isOver()) held = undefined;
    };
    const up = (event: PointerEvent) => {
      to(event);
      if (pressed !== undefined && !isThere(pressed)) pointer = undefined;
      pressed = undefined;
    };
    // Who scrolls brings another card under the pointer, and means that. A list that others make shorter scrolls too.
    const wheel = () => (scrolls = Date.now());
    const scrolled = () => {
      if (pointer && !isOver() && Date.now() - scrolls < 300) at(pointer.x, pointer.y);
    };
    // Who goes to a card by keys has left the pointer where it was, and means nothing by it until it moves.
    const focused = ({ target }: FocusEvent) => {
      if (pointer && (idOn(target as Element) !== undefined || (target as Element).closest("[data-way]"))) pointer.id = undefined;
      // What is open over the page gives the focus back, and the board takes it when its card is taken away.
      if (!(target as Element).closest("dialog") && (idOn(target as Element) !== undefined || !isLost())) hold(target as Element);
    };
    // The focus that a click left is shown from the first key on. Who goes on by Tab has lost nothing.
    const key = ({ key }: globalThis.KeyboardEvent) => {
      if (isOver()) return;
      if (key === "Tab") held = undefined;
      else if (idOn(document.activeElement) !== undefined) hold(document.activeElement);
    };
    const away = () => (pointer = rests = undefined);
    addEventListener("pointermove", to, { passive: true });
    addEventListener("pointerdown", down, { passive: true, capture: true });
    addEventListener("pointerup", up);
    addEventListener("wheel", wheel, { passive: true, capture: true });
    addEventListener("scroll", scrolled, { passive: true, capture: true });
    addEventListener("focusin", focused);
    addEventListener("keydown", key, { capture: true });
    document.documentElement.addEventListener("pointerleave", away);
    return () => {
      removeEventListener("pointermove", to);
      removeEventListener("pointerdown", down, { capture: true });
      removeEventListener("pointerup", up);
      removeEventListener("wheel", wheel, { capture: true });
      removeEventListener("scroll", scrolled, { capture: true });
      removeEventListener("focusin", focused);
      removeEventListener("keydown", key, { capture: true });
      document.documentElement.removeEventListener("pointerleave", away);
    };
  }, []);
}

/** The card that is pointed at, if a key may act on it. */
function pointed({ x, y, id, had }: Pointer): string | undefined {
  if (id === undefined) return undefined;
  if (under(x, y) === id) return id;
  return had && isInSight(document.querySelector(`#main [data-id="${CSS.escape(id)}"]:not(.beside *)`)) ? id : undefined;
}

/**
 * The work item a key acts on: the one with the focus; else the one that is open, while the focus is in it; else the one that is
 * pointed at; else the one that is open. A focus that a click left, and that the page so does not show, comes after the pointer.
 * One that it showed comes before it, also when somebody else has taken that work item away: a key is for nothing then, until the
 * person goes on, unless that one is open and says itself what became of it.
 *
 * Others move cards too. One that slid under a pointer that rests is not the one that somebody pointed at, so a key acts on
 * neither. Only a card that a key has just moved away is still meant, until the pointer moves: the same key can go on with it.
 */
export function aimed(beside: string | undefined): string | undefined {
  const at = document.activeElement;
  const focused = idOn(at);
  // On another page nobody has pointed at anything yet.
  const by = pointer?.page === pageAt() && pointer.id !== undefined ? pointer : undefined;
  // On a row that is no work item a key that acts on one is for nothing.
  if (focused !== undefined || at?.closest("[data-way]")) return (by?.leads && pointed(by)) || focused;
  // Nor does the pointer mean anything that an open one stands over, wherever it rests.
  if (at?.closest(".beside") || (beside !== undefined && !isInSight(document.querySelector(".stage > :first-child")))) return beside;
  if (isLost()) return held!.id === beside ? beside : undefined;
  return by ? pointed(by) : beside;
}

/** A key acted on this one. */
export function acted(id: string): void {
  if (pointer?.id === id) pointer.had = true;
}

const PLAIN = ({ metaKey, ctrlKey, altKey, shiftKey }: Pick<KeyboardEvent, "metaKey" | "ctrlKey" | "altKey" | "shiftKey">) => !metaKey && !ctrlKey && !altKey && !shiftKey;

/**
 * The rows of a page, each a link with its work item's id, or with `data-way` where it leads to something else: the arrows,
 * `j` and `k` go from one to the next, and closing a work item gives the focus back to its row. `before` is what stands before
 * the first, for the way back up. While `isDue` the rows are still to come, and the way down waits for them.
 */
export function useRows(root: RefObject<HTMLElement | null>, before?: RefObject<HTMLElement | null>, isDue = false): (event: KeyboardEvent) => void {
  const { item: beside } = useWhere();
  const { store } = useTeam();
  const last = useRef<string>(undefined);
  const rows = () => [...(root.current?.querySelectorAll<HTMLElement>("a:is([data-id], [data-way])") ?? [])];
  const nameOf = ({ dataset: { id, way } }: HTMLElement) => id ?? way!;
  const go = (row: HTMLElement | undefined | null) => {
    if (!row) return;
    last.current = nameOf(row);
    row.focus({ preventScroll: true });
    row.scrollIntoView({ block: "nearest" });
  };
  const the = (id: string | undefined) => (id === undefined ? undefined : rows().find((row) => store.now(nameOf(row)) === store.now(id)));

  // With the focus nowhere, an arrow goes to the row that had it last, else to the first.
  useLayoutEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      const at = document.activeElement;
      if ((at !== document.body && at?.id !== "main") || document.querySelector("dialog[open]") || event.defaultPrevented || !PLAIN(event)) return;
      // With a work item beside, these two go from one to the next there.
      if (!(["ArrowDown", "ArrowUp"].includes(event.key) || (!beside && ["j", "k"].includes(event.key)))) return;
      const row = the(last.current) ?? rows()[0];
      if (!row) return;
      event.preventDefault();
      go(row);
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  });

  const waits = useRef(false);
  useEffect(() => {
    if (isDue || !waits.current) return;
    waits.current = false;
    if (document.activeElement === before?.current) go(rows()[0]);
  }, [isDue]);

  const was = useRef(beside);
  useEffect(() => {
    if (was.current && !beside && document.activeElement === document.body) go(the(was.current));
    was.current = beside;
  });

  return (event) => {
    const at = event.target as HTMLElement;
    const by = { ArrowDown: 1, j: 1, ArrowUp: -1, k: -1 }[event.key];
    if (!PLAIN(event)) return;
    if (at === before?.current) {
      // In the box the other keys are for the words.
      waits.current = false;
      if (event.key !== "ArrowDown" || event.nativeEvent.isComposing) return;
      event.preventDefault();
      if (isDue) waits.current = true;
      else go(rows()[0]);
      return;
    }
    if (!root.current?.contains(at) || (!by && event.key !== "Home" && event.key !== "End")) return;
    event.preventDefault();
    const all = rows();
    if (!by) return go(event.key === "Home" ? all[0] : all.at(-1));
    // From a button of a row too, to the one that stands after it or before.
    const isAfter = (row: HTMLElement) => (at.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    const next = by > 0 ? all.find(isAfter) : all.findLast((row) => row !== at && !isAfter(row));
    if (next) go(next);
    else if (by < 0) before?.current?.focus();
  };
}
