// Where the keyboard's focus goes when what had it goes away: as near to where it was as it can. That is the same line, also when it
// reads otherwise now, else the next one of its list, the one before, the list's heading, what it stands in, and the top of the page.
// In a line it goes to the title and never to a button, so that a key which is pressed twice does nothing to a line that nobody has read.

import { useLayoutEffect, useRef, useSyncExternalStore, type RefObject } from "react";

/** What stands around something, from when it was there. */
export interface Near {
  line: HTMLElement | null;
  /** The others of its list, those after it first and then those before it, each from the nearest on. */
  others: HTMLElement[];
  part: HTMLElement | null;
  /** The panel, the window or the text that it stands in, from the innermost on. */
  holds: HTMLElement[];
}

const LINE = "li, .asks-you";
const HOLDS = "dialog, .beside, [data-texts]";
/** A second press of two comes within this time. */
const TWICE = 400;

export const theMain = (): HTMLElement | null => document.getElementById("main");
export const isDrawn = (one: HTMLElement | null | undefined): one is HTMLElement => !!one && one.isConnected && one.getClientRects().length > 0;

export function nearOf(at: Element): Near {
  const line = at.closest<HTMLElement>(LINE);
  const all = line ? [...(line.parentElement?.children ?? [])].filter((one): one is HTMLElement => one.matches(line.matches("li") ? "li" : ".asks-you")) : [];
  const nth = line ? all.indexOf(line) : 0;
  const holds: HTMLElement[] = [];
  for (let one = at.closest<HTMLElement>(HOLDS); one; one = one.parentElement?.closest<HTMLElement>(HOLDS) ?? null) holds.push(one);
  return { line, others: [...all.slice(nth + 1), ...all.slice(0, nth).reverse()], part: line?.parentElement?.closest("section") ?? null, holds };
}

/** What a line is called by. A comment has no title, and is read from its beginning. */
const titleOf = (line: HTMLElement): HTMLElement =>
  (line.matches(".comment, .event") ? null : line.querySelector<HTMLElement>(line.matches("li") ? "a" : "h2")) ?? line;

/** The nearest to it that is there now. */
export function nearest({ line, others, part, holds }: Near): HTMLElement | null {
  const next = [line, ...others].find(isDrawn);
  if (next) return titleOf(next);
  const heading = part?.querySelector<HTMLElement>(":scope > h2, :scope > header h2, :scope > .head h2");
  return isDrawn(heading) ? heading : (holds.find(isDrawn) ?? theMain());
}

/** Gives it the focus, and scrolls only as far as it takes to see it. */
export function goTo(to: HTMLElement | null | undefined, from?: Near): void {
  if (!to) return;
  // A heading or a line takes the focus only when it is said of it.
  if (to.tabIndex < 0 && !to.hasAttribute("tabindex")) to.tabIndex = -1;
  to.focus({ preventScroll: true });
  if (to !== theMain() && !to.matches(HOLDS)) to.scrollIntoView({ block: "nearest" });
  if (from?.line?.contains(to)) return;
  const at = performance.now();
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "Enter" && (event.repeat || performance.now() - at < TWICE)) event.preventDefault();
    else to.removeEventListener("keydown", onKey);
  };
  to.addEventListener("keydown", onKey);
  to.addEventListener("blur", () => to.removeEventListener("keydown", onKey), { once: true });
}

let said = "";
const hearing = new Set<() => void>();
/** For whoever hears the page and does not see it: one sentence, when somebody else took away what had the focus. */
export function says(words: string): void {
  said = words;
  for (const hears of hearing) hears();
}
export const useSaid = (): string => useSyncExternalStore((hears) => (hearing.add(hears), () => hearing.delete(hears)), () => said);

type Move = { from?: Near | undefined; to: () => HTMLElement | null | undefined; isBehind: boolean };
let moves: Move[] = [];
/**
 * Gives the focus on once the page is drawn, when nothing has it. Before a late frame several can ask: what the person did last
 * decides. What went behind a window (`isBehind`) counts only when nobody else asks, because whoever closed that window did something
 * else since. Of several of those it is the first: others had them go, and nobody here went from one to the next.
 */
function whenDrawn(move: Move): void {
  if (moves.push(move) > 1) return;
  requestAnimationFrame(() => {
    const all = moves;
    moves = [];
    if (document.activeElement && document.activeElement !== document.body) return;
    const own = all.filter(({ isBehind }) => !isBehind).reverse();
    for (const { from, to } of own.length > 0 ? own : all) {
      const place = to();
      if (place) return goTo(place, from);
    }
    goTo(theMain());
  });
}

/** For an act that takes away what it was pressed on: the focus stays near that. */
export function staysNear(near: Near | undefined): void {
  // It may stand among others by now.
  says("");
  const from = near?.line?.isConnected ? { ...nearOf(near.line), holds: near.holds } : near;
  whenDrawn({ from, to: () => from && nearest(from), isBehind: false });
}

/** For a button that brings something and goes: the focus goes to the first line that was not there before. */
export function goesToWhatComes(): void {
  const had = new Set<HTMLElement>(theMain()?.querySelectorAll("li"));
  whenDrawn({
    to: () => {
      const all = [...(theMain()?.querySelectorAll<HTMLElement>("li") ?? [])].filter(isDrawn);
      const first = all.find((line) => !had.has(line)) ?? all.find((line) => line.querySelector(".fresh"));
      return first && titleOf(first);
    },
    isBehind: false,
  });
}

/** For what can go while it has the focus: that stays near it. `took` hears that it went with the focus in it. */
export function useStaysNear<T extends HTMLElement>(took?: () => void, at?: RefObject<T | null>): RefObject<T | null> {
  const own = useRef<T>(null);
  const its = at ?? own;
  const hears = useRef(took);
  hears.current = took;
  useLayoutEffect(() => {
    const it = its.current!;
    return () => {
      // A window that it opened gives the focus back to what is gone: one that closes with it, or later when somebody else's answer took it away.
      const over = document.activeElement?.closest("dialog");
      const isIn = it.contains(document.activeElement);
      if (!isIn && !over) return;
      says("");
      const from = nearOf(it);
      const back = () => whenDrawn({ from, to: () => nearest(from), isBehind: !isIn });
      back();
      if (isIn) hears.current?.();
      else over?.addEventListener("close", back, { once: true });
    };
  }, []);
  return its;
}
