// The board: its lists as columns or one under the other, with what the filters leave.

import { defaultRangeExtractor, measureElement, useVirtualizer, type Range, type Virtualizer } from "@tanstack/react-virtual";
import {
  memo, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode,
} from "react";
import type { Item, Spot } from "../shapes.ts";
import { keysOf } from "../core/acts.ts";
import { above, columns, isFiltered, isOff, isUrgent, seenIn, unfiltered, type Column, type View } from "../core/view.ts";
import type { Shown } from "../core/store.ts";
import { BoardBar, Empty, Pills } from "./bar.tsx";
import { Icon } from "./icons.tsx";
import { called, CompleteOn, Face, ListMark, listName, numbered, standWord, Tag, Urgent, waitShort, waitWords } from "./looks.tsx";
import { Moves } from "./moves.tsx";
import { holdClick, spotAt, whyNot } from "./placing.ts";
import { Bar, Box, BoxOfAll, useChosen, useWide } from "./several.tsx";
import { useLastShown, useShown, useTeam, When } from "./team.tsx";
import { useOpenItem, useSetView, useUi, useView, useWhere, type OpenItem } from "./ui.tsx";

export function BoardPage(): ReactNode {
  const shown = useShown();
  const view = useView();
  const all = useMemo(() => columns(shown, view), [shown, view]);
  const out = useMemo(() => leftOut(shown, view, all), [shown, view, all]);
  const chosen = useChosen(all);
  const found = all.reduce((sum, { items }) => sum + items.length, 0);
  return (
    <div className="board">
      <h1 className="said">The board of {shown.team_name}</h1>
      <BoardBar found={found} out={out} />
      <Pills found={found} />
      {found === 0 && isFiltered(view) ? <Nothing you={shown.you} view={view} out={out} /> : <Lists shown={shown} view={view} all={all} chosen={chosen} />}
      <Bar count={chosen.length} />
    </div>
  );
}

function Nothing({ you, view, out: { off, hidden } }: { you: string; view: View; out: LeftOut }) {
  const set = useSetView();
  // Whoever is new goes to their own work, and thinks of no filter.
  const { assignee, ...rest } = view;
  if (assignee?.length === 1 && assignee[0] === you && !isFiltered(rest) && !view.state && off === 0 && hidden === 0) {
    return (
      <Empty icon="check" title="Nothing is assigned to you">
        <p className="quiet">What somebody assigns to you stands here.</p>
        <button type="button" onClick={() => set(unfiltered(view))}>Show everybody’s work</button>
      </Empty>
    );
  }
  return (
    <Empty icon="filter" title={off > 0 ? "Only what is put off fits these filters." : hidden > 0 ? "Only work items in hidden lists fit these filters." : "No work item fits these filters."}>
      {off > 0 && <button type="button" className="first" onClick={() => set({ ...view, state: "later" })}>Show what is put off</button>}
      {hidden > 0 && <button type="button" className={off > 0 ? undefined : "first"} onClick={() => set({ ...view, hidden: true })}>Show the hidden lists</button>}
      <button type="button" onClick={() => set(unfiltered(view))}>Take the filters off</button>
    </Empty>
  );
}

// The lists

/** Where the focus was, so that it does not fall off the page when a card leaves its list. */
interface Place {
  id: string;
  column: number;
  index: number;
}

function Lists({ shown, view, all, chosen: items }: { shown: Shown; view: View; all: Column[]; chosen: Item[] }) {
  const asList = view.as === "list";
  const open = useOpenItem();
  const { item: beside } = useWhere();
  const { store } = useTeam();
  const root = useRef<HTMLDivElement>(null);
  const place = useRef<Place | undefined>(undefined);
  const [want, setWant] = useState<string | undefined>();
  const [tab, setTab] = useState<string | undefined>();
  const [hold, setHold] = useState<Held | undefined>();
  const held = hold && { ...hold, id: store.now(hold.id) };
  const dropped = useRef<{ id: string; card: HTMLElement } | undefined>(undefined);
  const sizes = useRef(new Map<string, number>()).current;
  const drag = useDrag(root, dropped, setHold, shown, view, all);
  const chosen = useMemo(() => new Set(items.map(({ id }) => id)), [items]);
  const isWide = useWide();

  // The one card that Tab goes to: the last that had the focus, else the first.
  const stop = tab !== undefined && all.some(({ items }) => items.some(({ id }) => id === tab)) ? tab : all.find(({ items }) => items.length > 0)?.items[0]!.id;

  const go = useCallback((id: string | undefined) => {
    if (id === undefined) return;
    setTab(id);
    setWant(id);
  }, []);

  // Focus that was on a card, and is nowhere because the card went to another list or left the page, goes with it.
  useLayoutEffect(() => {
    const at = place.current;
    if (!at) return;
    const id = store.now(at.id);
    // Others move cards too: the next one is counted from where this one is by now, and not from where it got the focus.
    const column = all.findIndex(({ items }) => items.some((item) => item.id === id));
    if (column >= 0) place.current = { id, column, index: all[column]!.items.findIndex((item) => item.id === id) };
    if (document.activeElement && document.activeElement !== document.body) return;
    if (column >= 0) return go(id);
    const items = all[at.column]?.items ?? [];
    const next = items[Math.min(at.index, items.length - 1)] ?? all.find(({ items }) => items.length > 0)?.items[0];
    if (next && store.isSending(id)) return go(next.id);
    // Somebody else took it away. Whoever is about to press a key means that card and not the next one, so no card has the
    // focus until an arrow says where to.
    place.current = undefined;
    setTab(next?.id);
    setWant(undefined);
    root.current?.focus({ preventScroll: true });
  }, [all, go, store]);

  const now = useRef(all);
  now.current = all;
  const onFocus = useCallback((id: string) => {
    const all = now.current;
    const column = all.findIndex(({ items }) => items.some((item) => item.id === id));
    place.current = { id, column, index: all[column]?.items.findIndex((item) => item.id === id) ?? 0 };
    setTab(id);
    setWant(undefined);
  }, []);
  const onBlur = (event: React.FocusEvent) => {
    const to = event.relatedTarget as HTMLElement | null;
    // Nothing was focused in its place: the card is gone, or somebody clicked on nothing.
    if (!to && !event.target.isConnected) return;
    // Nor has anybody gone on who does something to those that are chosen, or is on the way there past the other lists.
    if (to?.closest("dialog, .several") || (to?.matches("button, input") && root.current?.contains(to))) return;
    if (!to && !document.hasFocus()) return;
    place.current = undefined;
  };

  const choose = useCallback((id: string, isRun: boolean) => {
    if (isRun) store.choice.runTo(id, now.current);
    else store.choice.turn(id);
    // The keys go on from the last one, whichever way it was chosen.
    root.current?.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`)?.focus({ preventScroll: true });
  }, [store]);
  // What had the focus as they were let go, the bar or a list's box, may have gone with them: it goes back to the card where it was.
  const isChoosing = chosen.size > 0;
  const had = useRef<Element | null>(null);
  useEffect(() => {
    const onFocusIn = ({ target }: FocusEvent) => void (had.current = target as Element);
    document.addEventListener("focusin", onFocusIn);
    return () => document.removeEventListener("focusin", onFocusIn);
  }, []);
  useEffect(() => {
    if (isChoosing || document.activeElement !== document.body || !had.current || had.current.isConnected) return;
    const id = place.current ? store.now(place.current.id) : stop;
    // It may be far down another list by now, and is brought in sight as one that was moved alone is.
    if (all.some(({ items }) => items.some((item) => item.id === id))) go(id);
    else root.current?.focus({ preventScroll: true });
  }, [isChoosing]);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const at = place.current;
    if (!at || !(event.target as HTMLElement).matches("[data-id]")) return;
    const items = all[at.column]?.items ?? [];
    const index = items.findIndex(({ id }) => id === at.id);
    if (event.shiftKey) {
      const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
      if (!by || !isWide || index < 0) return;
      event.preventDefault();
      const { id } = items[index + by] ?? items[index]!;
      store.choice.runTo(id, all, at.id);
      // At the end it has the focus already.
      return id === at.id ? undefined : go(id);
    }
    let next: string | undefined;
    const beside = (by: 1 | -1) => {
      for (let column = at.column + by; all[column]; column += by) {
        const { items } = all[column]!;
        if (items.length > 0) return items[Math.min(index, items.length - 1)]!.id;
      }
      return undefined;
    };
    if (event.key === "ArrowDown" || event.key === "j") next = items[index + 1]?.id ?? (asList ? beside_(all, at.column, 1) : undefined);
    else if (event.key === "ArrowUp" || event.key === "k") next = items[index - 1]?.id ?? (asList ? beside_(all, at.column, -1) : undefined);
    else if (event.key === "Home") next = items[0]?.id;
    else if (event.key === "End") next = items.at(-1)?.id;
    else if (event.key === "PageDown") next = items[Math.min(items.length - 1, index + 8)]?.id;
    else if (event.key === "PageUp") next = items[Math.max(0, index - 8)]?.id;
    else if (event.key === "ArrowRight" && !asList) next = beside(1);
    else if (event.key === "ArrowLeft" && !asList) next = beside(-1);
    else return;
    event.preventDefault();
    if (next) go(next);
  };

  // An arrow with the focus nowhere goes to the card that Tab would.
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      const at = document.activeElement;
      if ((at !== document.body && at !== root.current) || document.querySelector("dialog[open]")) return;
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
      // With a work item beside, these two go from one to the next there.
      const isLetter = !beside && ["j", "k"].includes(event.key);
      if (!isLetter && !["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight"].includes(event.key)) return;
      event.preventDefault();
      go(stop);
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, [stop, go, beside]);

  // Closing the work item beside gives the focus back to its card, unless it is somewhere else by now.
  const was = useRef(beside);
  useEffect(() => {
    if (was.current && !beside && document.activeElement === document.body) go(was.current);
    was.current = beside;
  }, [beside, go]);

  useMore(root, all.length, asList);
  useLong(root, all.map(({ list }) => list.name).join("\n"), asList);
  // A work item that opens can stand over its own card.
  useLayoutEffect(() => {
    if (beside) showColumn(root.current?.querySelector(`[data-id="${CSS.escape(beside)}"]`) ?? null);
  }, [beside]);

  // The name of its board there tells a card from another only while work of two of them is in sight.
  const isOfMany = useMemo(() => new Set(all.flatMap(({ items }) => items.flatMap(({ board_there }) => board_there || []))).size > 1, [all]);
  const common = { shown, open, beside, stop, want, onFocus, start: drag.start, held, sizes, chosen, choose, isWide, isOfMany };
  return (
    <div
      ref={root}
      tabIndex={-1}
      className={asList ? "lists as-list" : "lists as-columns"}
      style={{ "--lists": all.length } as React.CSSProperties}
      data-held={held && ""}
      data-choosing={isChoosing ? "" : undefined}
      onKeyDown={onKeyDown}
      onBlur={onBlur}
      onClickCapture={drag.click}
    >
      <Moves root={root} all={all} view={view} held={held?.id} dropped={dropped}>
        {asList ? <OneList all={all} {...common} /> : all.map((column) => <ColumnOf key={column.list.key} column={column} {...common} />)}
      </Moves>
    </div>
  );
}

function beside_(all: Column[], column: number, by: 1 | -1): string | undefined {
  for (let at = column + by; all[at]; at += by) {
    const { items } = all[at]!;
    if (items.length > 0) return by > 0 ? items[0]!.id : items.at(-1)!.id;
  }
  return undefined;
}

/** How many work items fit this view and are left out of it: those put off, and the others that are in a hidden list. */
export interface LeftOut {
  off: number;
  hidden: number;
}

function leftOut(shown: Shown, view: View, all: Column[]): LeftOut {
  const here = new Set(all.flatMap(({ items }) => items));
  const off = view.state ? [] : seenIn(shown, { ...view, state: "later" }).filter((item) => !here.has(item));
  const keys = shown.lists.filter(({ hidden }) => hidden).map(({ key }) => key);
  if (view.hidden || view.list || view.state === "later" || keys.length === 0) return { off: off.length, hidden: 0 };
  // What is finished stands as done in a hidden list too, and is not put off.
  const isOff = new Set(off);
  return { off: off.length, hidden: seenIn(shown, { ...view, list: keys }).filter((item) => !isOff.has(item)).length };
}

interface Common {
  shown: Shown;
  open: OpenItem;
  beside: string | undefined;
  stop: string | undefined;
  want: string | undefined;
  onFocus(id: string): void;
  start(event: PointerEvent, item: Item): void;
  held: Held | undefined;
  /** How high each card was when it was last on the page: one that comes from another list has the room it needs at once. */
  sizes: Map<string, number>;
  chosen: ReadonlySet<string>;
  choose(id: string, isRun: boolean): void;
  isWide: boolean;
  isOfMany: boolean;
}

/** How much of a list lies under what is done to those that are chosen, so that no card with the focus is there. */
const underBar = ({ chosen }: Common): number => (chosen.size > 0 ? 64 : 0);

/** The card that is held, and where it would go. */
interface Held {
  id: string;
  /** How much room it takes. */
  height: number;
  /** The list it is over, when it can go there, and how many of the others in it would be before it. */
  over?: string | undefined;
  gap?: number | undefined;
}

/**
 * How far each of these is from its place while a card is held: they close over the place it left, `own`, and make room
 * where it would go, `gap`, which counts the others alone. Either is -1 when it is not among these.
 */
function room(height: number, own: number, gap: number): (index: number) => number {
  return (index) => {
    if (index === own) return 0;
    const isAfter = own >= 0 && index > own;
    return (isAfter ? -height : 0) + (gap >= 0 && index - (isAfter ? 1 : 0) >= gap ? height : 0);
  };
}
/** Over nothing, or where nothing is put before another, the place it has stays open. */
const isBack = ({ over, gap }: Held, list: string): boolean => over === undefined || (over === list && gap === undefined);

/** Brings the whole of a card's column in sight: the board can be wider than the window. */
const showColumn = (card: Element | null): void => card?.closest(".column")?.scrollIntoView({ block: "nearest", inline: "nearest" });

/** Says at which ends the board goes on, so that a list out of sight is known of. */
export function useMore(root: React.RefObject<HTMLElement | null>, lists: number, asList: boolean): void {
  useLayoutEffect(() => {
    const box = root.current;
    if (!box || asList) return;
    const look = () => {
      box.toggleAttribute("data-more-before", box.scrollLeft > 4);
      box.toggleAttribute("data-more-after", box.scrollWidth - box.clientWidth - box.scrollLeft > 4);
    };
    look();
    box.addEventListener("scroll", look, { passive: true });
    const sizes = new ResizeObserver(look);
    sizes.observe(box);
    return () => {
      box.removeEventListener("scroll", look);
      sizes.disconnect();
    };
  }, [root, lists, asList]);
}

/** The name of a list at the head of its column: at most two lines of it, and the whole of it for whoever rests there. */
export const ListName = ({ id, name, count }: { id: string; name: string; count: number }) => <h2 id={id} title={name}><span className="its-words">{name}</span> <span className="quiet">{count.toLocaleString("en-US")}</span></h2>;

/** Says when one of the names takes two lines, so that every head is as high as that one and the cards begin on one line. */
export function useLong(root: React.RefObject<HTMLElement | null>, names: string, asList: boolean): void {
  useLayoutEffect(() => {
    const box = root.current;
    if (!box || asList) return;
    const look = () => {
      const heads = [...box.querySelectorAll<HTMLElement>(".its-words")];
      const line = heads[0] ? parseFloat(getComputedStyle(heads[0]).lineHeight) : 0;
      box.toggleAttribute("data-long", heads.some(({ offsetHeight }) => offsetHeight > 1.5 * line));
    };
    look();
    const sizes = new ResizeObserver(look);
    sizes.observe(box);
    return () => sizes.disconnect();
  }, [root, names, asList]);
}

/**
 * Brings one of a list in sight, from where the list stands now: what it last heard of its own scrolling can be a step behind,
 * and it would go back there. While somebody scrolls in Safari what is drawn stands off its place by what was measured above it
 * meanwhile, which the list makes good once they stop: that counts as well, or it would jump by as much.
 */
function bring(virtual: Virtualizer<HTMLDivElement, Element>, at: number): void {
  const box = virtual.scrollElement;
  const first = virtual.getVirtualItems()[0];
  if (box && first) virtual.scrollOffset = box.scrollTop + virtual.measurementsCache[first.index]!.start - first.start;
  virtual.scrollToIndex(at, { align: "auto" });
}

/** Brings the wanted card on the page, and gives it the focus once it is there. */
function useWanted(want: string | undefined, index: number, scroll: (index: number) => void, box: React.RefObject<HTMLElement | null>): void {
  const to = useRef(scroll);
  to.current = scroll;
  useLayoutEffect(() => {
    if (want === undefined || index < 0) return;
    to.current(index);
    let frame = 0;
    let tries = 0;
    const focus = () => {
      const card = box.current?.querySelector<HTMLElement>(`[data-id="${CSS.escape(want)}"]`);
      if (card) {
        card.focus({ preventScroll: true });
        return showColumn(card);
      }
      if (tries++ < 30) frame = requestAnimationFrame(focus);
    };
    focus();
    return () => cancelAnimationFrame(frame);
  }, [want, index, box]);
}

/** Brings a work item that this person has just added on the page: it comes last, which can be far down. */
function useNewest(items: (Item | undefined)[], scroll: (index: number) => void): void {
  const at = items.findLastIndex((item) => item?.id.startsWith("new-"));
  const id = items[at]?.id;
  const to = useRef(() => {});
  to.current = () => scroll(at);
  useLayoutEffect(() => {
    if (id) to.current();
  }, [id]);
}

/** What is in sight, and the card with the focus wherever it is: a page without it would lose the focus. */
const withOne = (index: number) => (range: Range): number[] => {
  const seen = defaultRangeExtractor(range);
  return index < 0 || seen.includes(index) ? seen : [...seen, index].sort((a, b) => a - b);
};

/** Keeps the card with the focus in sight when an act of this tab's, or its answer, puts it elsewhere among these. */
function useFollowed({ mine }: Shown, items: (Item | undefined)[], scroll: (index: number) => void): void {
  const had = useRef(items);
  useLayoutEffect(() => {
    const before = had.current;
    had.current = items;
    const id = document.activeElement?.closest<HTMLElement>("[data-id]")?.dataset.id;
    if (before === items || id === undefined || !mine?.has(id)) return;
    const [was, is] = [before, items].map((all) => all.findIndex((item) => item?.id === id)) as [number, number];
    if (was >= 0 && is >= 0 && was !== is) scroll(is);
  });
}

function ColumnOf({ column, ...common }: Common & { column: Column }) {
  const { list, items, past } = column;
  const { shown } = common;
  const ui = useUi();
  const box = useRef<HTMLDivElement>(null);
  const stop = items.findIndex(({ id }) => id === common.stop);
  const virtual = useVirtualizer({
    count: items.length,
    getScrollElement: () => box.current,
    estimateSize: (at) => common.sizes.get(items[at]!.id) ?? 66 + 20 * Math.min(4, Math.ceil(items[at]!.title.length / 34)),
    measureElement: (line, entry, virtual) => {
      const size = measureElement(line, entry, virtual);
      const { id } = line.querySelector<HTMLElement>("[data-id]")?.dataset ?? {};
      if (id) common.sizes.set(id, size);
      return size;
    },
    getItemKey: (at) => items[at]!.id,
    overscan: 4,
    scrollPaddingEnd: underBar(common),
    rangeExtractor: withOne(stop),
  });
  const scroll = (at: number) => bring(virtual, at);
  useWanted(common.want, items.findIndex(({ id }) => id === common.want), scroll, box);
  useNewest(items, scroll);
  useFollowed(shown, items, scroll);
  const name = useId();
  const last = useLastShown();
  const isEmpty = last.items.length === 0;
  // Nothing at all, and not only nothing that the filter leaves. What ended counts where finished work goes, and nowhere else.
  const isBare = !isEmpty && items.length === 0 && !last.items.some((item) => item.list === list.key && (list.key === shown.finished_list || !isOff(item)));
  const { held } = common;
  const own = held ? items.findIndex(({ id }) => id === held.id) : -1;
  const isOver = held?.over === list.key;
  const gap = !held ? -1 : own >= 0 && isBack(held, list.key) ? own : isOver ? held.gap ?? -1 : -1;
  const by = room(held?.height ?? 0, own, gap);
  return (
    <section className="column" data-list={past ? undefined : list.key} data-past={past ? list.key : undefined} data-aimed={isOver && (own < 0 || held.gap !== undefined) ? "" : undefined} aria-labelledby={name}>
      <header>
        <ListMark shown={shown} list={list.key} />
        <ListName id={name} name={list.name} count={items.length} />
        <BoxOfAll column={column} chosen={common.chosen} />
        {!past && (
          <button type="button" className="quiet-act" aria-label={`Add a work item to ${list.name}`} title={`Add a work item to ${list.name}`} onClick={() => ui.setOver({ is: "add", list: list.key })}><Icon is="add" /></button>
        )}
      </header>
      {past && <PastList name={list.name} />}
      {isEmpty && !past && list.key === shown.lists.find(({ hidden }) => !hidden)?.key && (
        <div className="first-card">
          <p><b>The first card goes here</b></p>
          <p className="quiet">A card is a work item, one thing to do. It begins on the left, and moves to the right as it gets done.</p>
          <button type="button" className="first" onClick={() => ui.setOver({ is: "add", list: list.key })}>Add the first one</button>
        </div>
      )}
      {!past && isBare && (
        <p className="no-cards">Nothing is in {list.name} now. <span className="by-pointer">Drag a card here</span><span className="by-touch">Open a card to move it here</span>, or <button type="button" className="plain" onClick={() => ui.setOver({ is: "add", list: list.key })}>add one</button></p>
      )}
      <div className="cards" ref={box} tabIndex={-1}>
        <ul style={{ height: virtual.getTotalSize() + (own < 0 && gap >= 0 ? held!.height : 0) }}>
          {virtual.getVirtualItems().map(({ index, key, start }) => (
            <li
              key={key} ref={virtual.measureElement} data-index={index} aria-setsize={items.length} aria-posinset={index + 1}
              data-at={start} data-held={index === own ? "" : undefined} style={{ transform: `translateY(${start + by(index)}px)` }}
            >
              <Card item={items[index]!} {...cardOf(common, items[index]!)} />
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

function PastList({ name }: { name: string }) {
  const { act } = useTeam();
  const { lists } = useShown();
  return (
    <button type="button" className="plain small" onClick={() => act({ do: "lists", was: keysOf(lists), lists: [...keysOf(lists), name] })}>
      Not on the board any more. Bring it back
    </button>
  );
}

function cardOf({ shown, open, beside, stop, onFocus, start, chosen, choose, isWide, isOfMany }: Common, item: Item) {
  return {
    under: above(shown, item)?.title, who: called(shown, item.assignee), waits: waitWords(shown, item), ...waitShort(shown, item), address: open.address(item.id), click: open.click, onFocus, start,
    isOpen: item.id === beside, isStop: item.id === stop, isChosen: chosen.has(item.id), choose, isWide, from: isOfMany && !item.key ? item.board_there : undefined,
  };
}

interface CardOf extends ReturnType<typeof cardOf> {
  item: Item;
}

let resting = 0;
/** Reads a work item ahead once the pointer rests on it, and not every one that scrolls by under it. */
function rest(then?: () => void): void {
  clearTimeout(resting);
  if (then) resting = window.setTimeout(then, 60);
}

/** A click with Shift chooses all from the last one that was chosen to this one. Any other opens it. */
const pressed = ({ click, choose, isWide }: CardOf, id: string) => (event: React.MouseEvent) => {
  if (!isWide || !event.shiftKey || event.metaKey || event.ctrlKey || event.altKey) return click(event, id);
  event.preventDefault();
  choose(id, true);
};
/** Nothing is marked as text on the way from one card to another. */
const marksNothing = (event: React.MouseEvent) => event.shiftKey && event.preventDefault();

const Card = memo(function Card(of: CardOf) {
  const { item, from, under, who, waits, waitsOn, waitsMore, address, onFocus, start, isOpen, isStop, isChosen, choose, isWide } = of;
  const { store } = useTeam();
  return (
    <>
      <a
        href={address}
        className={isOff(item) ? "card ended" : "card"}
        data-id={item.id}
        aria-current={isOpen || undefined}
        tabIndex={isStop ? 0 : -1}
        draggable={false}
        onMouseDown={marksNothing}
        onClick={pressed(of, item.id)}
        onFocus={() => onFocus(item.id)}
        onPointerEnter={() => rest(() => store.ahead(item.id))}
        onPointerLeave={() => rest()}
        onPointerDown={(event) => start(event, item)}
      >
        <About item={item} from={from} isChosen={isChosen} under={under} who={who} waits={waits} waitsOn={waitsOn} waitsMore={waitsMore} />
      </a>
      {isWide && <Box item={item} isChosen={isChosen} choose={choose} />}
    </>
  );
});

export function About({ item, from, isRow, isChosen, under, who, waits, waitsOn, waitsMore }: { /** Its board in another tool, where work of several is in sight. */ from?: string | undefined; /** It is a row, whose number has room for nothing beside it. */ isRow?: boolean } & Pick<CardOf, "item" | "isChosen" | "under" | "who" | "waits" | "waitsOn" | "waitsMore">) {
  // How it ended is asked where the work item is open. On a card the long word would take a second line.
  const word = item.stands === "ended" ? "Ended" : standWord(item);
  return (
    <>
      <span className="number">{numbered(item)}{from && !isRow && <> · <span className="cut">{from}</span></>}{word && ` · ${word.toLowerCase()}`}{isChosen && <span className="said">, chosen</span>}{!!item.files && <span className="has-files" title="Has files"><Icon is="clip" /><span className="said">, has files</span></span>}</span>
      <span className="title">{item.title}</span>
      <span className="about">
        {from && isRow && <span className="from cut" title={from}>{from}</span>}
        {isUrgent(item) && <Urgent />}
        <CompleteOn item={item} />
        {item.tags.map((tag) => <Tag key={tag} tag={tag} />)}
        {item.comments > 0 && <span className="talk" title="Comments"><Icon is="comment" />{item.comments}<span className="said"> comments</span></span>}
        {waits && <span className="talk waits-on" title={`Waits on ${waits}`}><Icon is="waits" /><span className="said">Waits on {waits}</span><bdi className="cut" aria-hidden="true">{waitsOn}</bdi>{!!waitsMore && <span aria-hidden="true">+{waitsMore}</span>}</span>}
        {under && <span className="tag under" title={`Under ${under}`}><Icon is="goal" /><span className="cut">{under}</span></span>}
      </span>
      <span className="who" title={item.assignee ?? "Nobody"}>
        <Face name={item.assignee} id={item.assignee_id} /><span className="said">{item.assignee ? `Assigned to ${who}` : "Assigned to nobody"}</span>
      </span>
    </>
  );
}

type Row = { list: Column; item?: undefined } | { list: Column; item: Item; at: number };

function OneList({ all, ...common }: Common & { all: Column[] }) {
  const { shown } = common;
  const box = useRef<HTMLDivElement>(null);
  const rows = useMemo(
    () => all.flatMap((list): Row[] => [{ list }, ...list.items.map((item, at) => ({ list, item, at }))]),
    [all],
  );
  const stop = rows.findIndex(({ item }) => item !== undefined && item.id === common.stop);
  const virtual = useVirtualizer({
    count: rows.length,
    getScrollElement: () => box.current,
    estimateSize: (at) => (rows[at]!.item ? 40 : 44),
    getItemKey: (at) => rows[at]!.item?.id ?? `list ${rows[at]!.list.list.key}`,
    overscan: 8,
    scrollPaddingEnd: underBar(common),
    rangeExtractor: withOne(stop),
  });
  const wanted = rows.findIndex(({ item }) => item !== undefined && item.id === common.want);
  const scroll = (at: number) => bring(virtual, at);
  useWanted(common.want, wanted, scroll, box);
  const items = useMemo(() => rows.map(({ item }) => item), [rows]);
  useNewest(items, scroll);
  useFollowed(shown, items, scroll);
  const { held } = common;
  const own = held ? rows.findIndex(({ item }) => item?.id === held.id) : -1;
  const over = held?.over === undefined ? -1 : rows.findIndex(({ list, item }) => !item && !list.past && list.list.key === held.over);
  const gap = !held ? -1 : own >= 0 && isBack(held, rows[own]!.list.list.key) ? own
    : over >= 0 && held.gap !== undefined ? over + 1 + held.gap - (own >= 0 && own < over ? 1 : 0) : -1;
  const by = room(held?.height ?? 0, own, gap);
  const aimed = over >= 0 && (own < 0 || held!.gap !== undefined || rows[own]!.list !== rows[over]!.list) ? over : -1;
  return (
    <div className="rows" ref={box} tabIndex={-1}>
      <ul style={{ height: virtual.getTotalSize() }}>
        {virtual.getVirtualItems().map(({ index, key, start }) => {
          const row = rows[index]!;
          const { list, past, items } = row.list;
          return (
            <li
              key={key} ref={virtual.measureElement} data-index={index} data-list={past ? undefined : list.key} data-past={past ? list.key : undefined} data-aimed={index === aimed ? "" : undefined}
              data-at={start} data-held={index === own ? "" : undefined} style={{ transform: `translateY(${start + by(index)}px)` }}
            >
              {row.item ? <Line item={row.item} {...cardOf(common, row.item)} /> : <BoxOfAll column={row.list} chosen={common.chosen} />}
              {!row.item && (
                <h2><ListMark shown={shown} list={list.key} />{list.name} <span className="quiet">{items.length}</span>{past && <PastList name={list.name} />}</h2>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

const Line = memo(function Line(of: CardOf) {
  const { item, from, under, who, waits, waitsOn, waitsMore, address, onFocus, start, isOpen, isStop, isChosen, choose, isWide } = of;
  const { store } = useTeam();
  return (
    <>
      {isWide && <Box item={item} isChosen={isChosen} choose={choose} />}
      <a
        href={address}
        className={isOff(item) ? "line ended" : "line"}
        data-id={item.id}
        aria-current={isOpen || undefined}
        tabIndex={isStop ? 0 : -1}
        draggable={false}
        onMouseDown={marksNothing}
        onClick={pressed(of, item.id)}
        onFocus={() => onFocus(item.id)}
        onPointerEnter={() => rest(() => store.ahead(item.id))}
        onPointerLeave={() => rest()}
        onPointerDown={(event) => start(event, item)}
      >
        <span className="in-line">
          <About item={item} from={from} isRow isChosen={isChosen} under={under} who={who} waits={waits} waitsOn={waitsOn} waitsMore={waitsMore} />
          <span className="quiet changed"><When at={item.updated_at} /></span>
        </span>
      </a>
    </>
  );
});

// Drag and drop

/** Where a card would go: into a list, and there beside others where the list is in the board's order. */
interface Aim {
  list: string;
  place?: Spot | undefined;
  /** How many of the others there would be before it. */
  gap?: number | undefined;
  /** Why it has no place of its own there. */
  why?: string | undefined;
  /** The board has this list no more, so that nothing goes there. */
  past?: boolean;
}

/**
 * Dragging a card within its list or to another with the mouse or a pen. A finger scrolls, and moves a card from its list's
 * name beside it.
 */
function useDrag(
  root: React.RefObject<HTMLDivElement | null>, dropped: React.RefObject<{ id: string; card: HTMLElement } | undefined>,
  setHeld: (held: Held | undefined) => void, shown: Shown, view: View, all: Column[],
) {
  const { act, store } = useTeam();
  const over = useRef(false);
  const now = useRef({ act, store, shown, view, all });
  now.current = { act, store, shown, view, all };
  const start = useCallback(
    (event: PointerEvent, item: Item) => {
      if (event.button !== 0 || event.pointerType === "touch" || event.metaKey || event.ctrlKey || event.shiftKey) return;
      const [x, y] = [event.clientX, event.clientY];
      const card = event.currentTarget as HTMLElement;
      const box = card.getBoundingClientRect();
      let { offsetHeight: height } = card.parentElement!;
      let ghost: HTMLElement | undefined;
      let target: Aim | undefined;
      let last = { x, y };
      let frame = 0;
      const aimed = (): Aim | undefined => {
        const { store, shown, view, all } = now.current;
        const under = document.elementFromPoint(last.x, last.y);
        const box = under?.closest<HTMLElement>(".column, .rows");
        if (!box) return undefined;
        // By the places these have with no card held: what makes room for it goes from under the pointer, and would come back.
        const top = box.querySelector("ul")!.getBoundingClientRect().top;
        const lines = [...box.querySelectorAll<HTMLElement>("li[data-at]")].map((line) => {
          const at = top + Number(line.dataset.at);
          return { at, end: at + line.offsetHeight, list: line.dataset.list ?? line.dataset.past, id: line.querySelector<HTMLElement>("[data-id]")?.dataset.id };
        });
        const list = box.matches(".rows") ? (lines.find(({ end }) => last.y < end) ?? lines.at(-1))?.list : box.dataset.list ?? box.dataset.past;
        const id = store.now(item.id);
        const isOn = lines.some((line) => line.id === id && last.y >= line.at && last.y < line.end && (line.list ?? list) === list);
        const isIn = shown.byId.get(id)?.list === list;
        if (!list || (isIn && isOn)) return undefined;
        const why = whyNot(shown, view, list);
        const name = listName(shown, list);
        if (!shown.lists.some(({ key }) => key === list)) return { list, why: isIn ? why!.text : why!.short, past: true };
        if (why) return { list, why: isIn ? why.text : `Goes to ${name}. ${why.short}` };
        const items = all.find((column) => column.list.key === list)?.items ?? [];
        const others = items.filter((one) => one.id !== id);
        const cards = lines.filter((line) => line.id !== undefined && line.id !== id && (line.list ?? list) === list);
        const next = cards.find(({ at, end }) => last.y < (at + end) / 2);
        const near = others.findIndex((one) => one.id === (next ?? cards.at(-1))?.id);
        const index = next || near < 0 ? Math.max(near, 0) : near + 1;
        // Where it stands already nothing is done.
        if (isIn && index === items.findIndex((one) => one.id === id)) return undefined;
        return { list, place: spotAt(others, index), gap: index };
      };
      const aim = () => {
        const next = aimed();
        // As a row it takes less room than as a card.
        const is = root.current?.querySelector<HTMLElement>("li[data-held]")?.offsetHeight ?? height;
        const isOther = is !== height || next?.list !== target?.list || next?.gap !== target?.gap;
        height = is;
        if (isOther) setHeld({ id: item.id, height, over: next?.past ? undefined : next?.list, gap: next?.gap });
        if (next?.why !== target?.why) say(next?.why);
        target = next;
      };
      const say = (why: string | undefined) => {
        ghost!.querySelector(".why")?.remove();
        if (why) ghost!.append(Object.assign(document.createElement("span"), { className: "why", textContent: why }));
        stand();
      };
      /** What it says is all in the window: above it where there is no room below, and not over an edge beside it. */
      const stand = () => {
        const why = ghost!.querySelector<HTMLElement>(".why");
        if (!why) return;
        const [left, bottom] = [box.left + last.x - x, box.bottom + last.y - y];
        why.toggleAttribute("data-above", bottom + why.offsetHeight + 12 > innerHeight);
        why.style.left = `${Math.max(8, Math.min(left, innerWidth - why.offsetWidth - 8)) - left}px`;
      };
      // Near an edge what is under it scrolls on.
      const scroll = () => {
        const lists = root.current;
        // Whoever has gone to another page meanwhile holds nothing any more.
        if (!lists) return end(false);
        const edges = lists.getBoundingClientRect();
        const by = (at: number, from: number, to: number) => (at < from + 50 ? -14 : at > to - 50 ? 14 : 0);
        lists.scrollLeft += by(last.x, edges.left, edges.right);
        const cards = document.elementFromPoint(last.x, last.y)?.closest<HTMLElement>(".cards, .rows");
        if (cards) {
          const { top, bottom } = cards.getBoundingClientRect();
          cards.scrollTop += by(last.y, top, bottom);
        }
        aim();
        frame = requestAnimationFrame(scroll);
      };
      const move = (event: globalThis.PointerEvent) => {
        last = { x: event.clientX, y: event.clientY };
        if (!ghost) {
          if (Math.hypot(last.x - x, last.y - y) < 5) return;
          ghost = card.cloneNode(true) as HTMLElement;
          ghost.removeAttribute("data-id");
          ghost.classList.add("ghost");
          ghost.setAttribute("aria-hidden", "true");
          ghost.style.width = `${box.width}px`;
          document.body.append(ghost);
          document.documentElement.classList.add("dragging");
          setHeld({ id: item.id, height });
          frame = requestAnimationFrame(scroll);
        }
        ghost.style.transform = `translate(${box.left + last.x - x}px, ${box.top + last.y - y}px)`;
        stand();
        aim();
      };
      const end = (drop: boolean, isDown = false) => {
        const { store } = now.current;
        removeEventListener("pointermove", move);
        removeEventListener("pointerup", up);
        removeEventListener("pointercancel", cancel);
        removeEventListener("keydown", escape, true);
        cancelAnimationFrame(frame);
        document.documentElement.classList.remove("dragging");
        if (!ghost) return;
        // From where it is let go it is drawn going to its place (`Moves`, which takes this one away), if the board is still there.
        const card = ghost;
        dropped.current = { id: store.now(item.id), card };
        setHeld(undefined);
        setTimeout(() => {
          card.remove();
          if (dropped.current?.card === card) dropped.current = undefined;
        });
        holdClick(over, isDown);
        if (!drop || !target) return;
        const { list, place, past } = target;
        const { act, shown, view } = now.current;
        const id = store.now(item.id);
        if (place) return act({ do: "move", id, list, place }, { view });
        if (!past && shown.byId.get(id)?.list !== list) return act({ do: "move", id, list });
        const why = whyNot(shown, view, list);
        if (why) store.say(why.text, why.order);
      };
      const up = () => end(true);
      const cancel = () => end(false);
      const escape = (event: globalThis.KeyboardEvent) => {
        if (event.key !== "Escape" || !ghost) return;
        event.preventDefault();
        event.stopPropagation();
        end(false, true);
      };
      addEventListener("pointermove", move);
      addEventListener("pointerup", up);
      addEventListener("pointercancel", cancel);
      addEventListener("keydown", escape, true);
    },
    [root, dropped, setHeld],
  );
  const click = (event: React.MouseEvent) => {
    if (!over.current) return;
    event.preventDefault();
    event.stopPropagation();
  };
  return { start, click };
}
