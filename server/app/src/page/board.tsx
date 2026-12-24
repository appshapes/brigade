// The board: its lists as columns or one under the other, with what the filters leave.

import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";
import {
  memo, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode,
} from "react";
import type { Item, Spot } from "../shapes.ts";
import { keysOf } from "../core/acts.ts";
import {
  above, columns, inOrder, isFiltered, NOBODY, NONE, personNow, unfiltered, type Column, type Many, type Sort, type View,
} from "../core/view.ts";
import type { Shown } from "../core/store.ts";
import { Face, ListMark, listName, numbered, Tag } from "./looks.tsx";
import { spotAt, whyNot } from "./placing.ts";
import { useShown, useTeam, When } from "./team.tsx";
import { useOpenItem, useSetView, useUi, useView, useWhere, useWords, type OpenItem } from "./ui.tsx";

export function BoardPage(): ReactNode {
  const shown = useShown();
  const view = useView();
  const all = useMemo(() => columns(shown, view), [shown, view]);
  const hidden = useMemo(() => inHidden(shown, view), [shown, view]);
  const found = all.reduce((sum, { items }) => sum + items.length, 0);
  return (
    <>
      <h1 className="said">The board of {shown.team_name}</h1>
      <Filters shown={shown} view={view} found={found} />
      {found === 0 && isFiltered(view) ? <Nothing view={view} hidden={hidden} /> : <Lists shown={shown} view={view} all={all} hidden={hidden} />}
    </>
  );
}

function Nothing({ view, hidden }: { view: View; hidden: number }) {
  const set = useSetView();
  return (
    <div className="nothing">
      <p>{hidden > 0 ? "Only work items in hidden lists fit these filters." : "No work item fits these filters."}</p>
      <HiddenOnes count={hidden} />
      <button type="button" onClick={() => set(unfiltered(view))}>Take the filters off</button>
    </div>
  );
}

// The filters

const BY: [Many, string][] = [["list", "List"], ["assignee", "Assigned to"], ["tag", "Tag"], ["roadmap", "Roadmap item"]];

function Filters({ shown, view, found }: { shown: Shown; view: View; found: number }) {
  const ui = useUi();
  const set = useSetView();
  const [words, type] = useWords(view.words ?? "", (text) => {
    const { words: _, ...rest } = view;
    set(text ? { ...rest, words: text } : rest);
  });
  const names = (by: Many): string =>
    (view[by] ?? [])
      .map((key) => {
        if (key === NOBODY) return "Nobody";
        if (key === NONE) return "None";
        if (by === "list") return listName(shown, key);
        if (by === "assignee") return shown.people.find(({ id }) => id === personNow(shown, key))?.name ?? "somebody the board does not know";
        const item = by === "roadmap" ? shown.byId.get(key) : undefined;
        return item ? `${item.number} ${item.title}` : key;
      })
      .join(", ");
  const { state, sort, as, ...rest } = view;
  const change = (next: View) => set({ ...view, ...next });
  return (
    <div className="filters" role="toolbar" aria-label="Filters and order">
      <input type="search" aria-label="Words in the title, or a number" placeholder="Title or number" value={words} onChange={({ target }) => type(target.value)} />
      {BY.map(([by, name]) => (
        <span key={by} className={view[by] ? "filter on" : "filter"}>
          <button type="button" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "filter", by })}>
            {name}{view[by] && <b>{names(by)}</b>}
          </button>
          {view[by] && (
            <button
              type="button"
              aria-label={`Take off the filter: ${name} ${names(by)}`}
              onClick={() => {
                const { [by]: _, ...others } = view;
                set(others);
              }}
            >×</button>
          )}
        </span>
      ))}
      <select
        aria-label="Open or closed"
        value={state ?? "open"}
        onChange={({ target }) => {
          const base = { ...rest, ...(sort && { sort }), ...(as && { as }) };
          set(target.value === "open" ? base : { ...base, state: target.value as "closed" });
        }}
      >
        <option value="open">Open</option>
        <option value="closed">Closed</option>
        <option value="all">Open and closed</option>
      </select>
      <select
        aria-label="Order"
        value={sort ?? "place"}
        onChange={({ target }) => set(target.value === "place" ? inOrder(view) : { ...view, sort: target.value as Sort })}
      >
        <option value="place">The board's order</option>
        <option value="number">Highest number first</option>
        <option value="changed">Last changed first</option>
      </select>
      <span className="either" role="group" aria-label="Shown as">
        <button type="button" aria-pressed={!as} onClick={() => as && set({ ...rest, ...(state && { state }), ...(sort && { sort }) })}>Columns</button>
        <button type="button" aria-pressed={!!as} onClick={() => change({ as: "list" })}>Rows</button>
      </span>
      <span className="quiet count" role="status">{found} {found === 1 ? "work item" : "work items"}</span>
    </div>
  );
}

// The lists

/** Where the focus was, so that it does not fall off the page when a card leaves its list. */
interface Place {
  id: string;
  column: number;
  index: number;
}

function Lists({ shown, view, all, hidden }: { shown: Shown; view: View; all: Column[]; hidden: number }) {
  const asList = view.as === "list";
  const open = useOpenItem();
  const { item: beside } = useWhere();
  const { store } = useTeam();
  const root = useRef<HTMLDivElement>(null);
  const place = useRef<Place | undefined>(undefined);
  const [want, setWant] = useState<string | undefined>();
  const [tab, setTab] = useState<string | undefined>();
  const drag = useDrag(root, shown, view, all);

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
    if (!at || (document.activeElement && document.activeElement !== document.body)) return;
    const id = store.now(at.id);
    if (all.some(({ items }) => items.some((item) => item.id === id))) return go(id);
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
    if (to?.closest("dialog")) return;
    if (!to && !document.hasFocus()) return;
    place.current = undefined;
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    const at = place.current;
    if (!at || !(event.target as HTMLElement).matches("[data-id]")) return;
    const items = all[at.column]?.items ?? [];
    const index = items.findIndex(({ id }) => id === at.id);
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

  const common = { shown, open, beside, stop, want, onFocus, start: drag.start };
  return (
    <div
      ref={root}
      tabIndex={-1}
      className={asList ? "lists as-list" : "lists as-columns"}
      onKeyDown={onKeyDown}
      onBlur={onBlur}
      onClickCapture={drag.click}
    >
      {asList ? <OneList all={all} {...common} /> : all.map((column) => <ColumnOf key={column.list.key} column={column} {...common} />)}
      <HiddenOnes count={hidden} />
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

/** How many work items of this view are in lists that are left out of it. */
function inHidden(shown: Shown, view: View): number {
  if (view.hidden || view.list) return 0;
  const keys = shown.lists.filter(({ hidden }) => hidden).map(({ key }) => key);
  return keys.length === 0 ? 0 : columns(shown, { ...view, list: keys }).reduce((sum, { items, past }) => sum + (past ? 0 : items.length), 0);
}

/** Says so, so that nobody looks for a work item that is there. */
function HiddenOnes({ count }: { count: number }) {
  const shown = useShown();
  const view = useView();
  const set = useSetView();
  if (count === 0) return null;
  return (
    <button type="button" className="hidden-ones" onClick={() => set({ ...view, hidden: true })}>
      {count} more in {shown.lists.filter(({ hidden }) => hidden).map(({ name }) => name).join(", ")}
    </button>
  );
}

interface Common {
  shown: Shown;
  open: OpenItem;
  beside: string | undefined;
  stop: string | undefined;
  want: string | undefined;
  onFocus(id: string): void;
  start(event: PointerEvent, item: Item): void;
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
      if (card) return card.focus({ preventScroll: true });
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
    if (before === items || id === undefined || id !== mine) return;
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
    estimateSize: (at) => 66 + 20 * Math.min(4, Math.ceil(items[at]!.title.length / 34)),
    getItemKey: (at) => items[at]!.id,
    overscan: 4,
    rangeExtractor: withOne(stop),
  });
  const scroll = (at: number) => virtual.scrollToIndex(at, { align: "auto" });
  useWanted(common.want, items.findIndex(({ id }) => id === common.want), scroll, box);
  useNewest(items, scroll);
  useFollowed(shown, items, scroll);
  const name = useId();
  return (
    <section className="column" data-list={past ? undefined : list.key} aria-labelledby={name}>
      <header>
        <ListMark shown={shown} list={list.key} />
        <h2 id={name}>{list.name} <span className="quiet">{items.length}</span></h2>
        {!past && (
          <button type="button" className="plain" aria-label={`Add a work item to ${list.name}`} onClick={() => ui.setOver({ is: "add", list: list.key })}>+</button>
        )}
      </header>
      {past && <PastList name={list.name} />}
      <div className="cards" ref={box} tabIndex={-1}>
        <ul style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map(({ index, key, start }) => (
            <li
              key={key} ref={virtual.measureElement} data-index={index} aria-setsize={items.length} aria-posinset={index + 1}
              style={{ transform: `translateY(${start}px)` }}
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

function cardOf({ shown, open, beside, stop, onFocus, start }: Common, item: Item) {
  return {
    under: above(shown, item)?.title, address: open.address(item.id), click: open.click, onFocus, start,
    isOpen: item.id === beside, isStop: item.id === stop,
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

const Card = memo(function Card({ item, under, address, click, onFocus, start, isOpen, isStop }: CardOf) {
  const { store } = useTeam();
  return (
    <a
      href={address}
      className={item.closed ? "card closed" : "card"}
      data-id={item.id}
      aria-current={isOpen || undefined}
      tabIndex={isStop ? 0 : -1}
      draggable={false}
      onClick={(event) => click(event, item.id)}
      onFocus={() => onFocus(item.id)}
      onPointerEnter={() => rest(() => store.ahead(item.id))}
      onPointerLeave={() => rest()}
      onPointerDown={(event) => start(event, item)}
    >
      <About item={item} under={under} />
    </a>
  );
});

function About({ item, under }: { item: Item; under: string | undefined }) {
  return (
    <>
      <span className="number">{numbered(item)}{item.closed && " · closed"}</span>
      <span className="title">{item.title}</span>
      <span className="about">
        {under && <span className="under" title={`Under ${under}`}>{under}</span>}
        {item.tags.map((tag) => <Tag key={tag} tag={tag} />)}
        {item.comments > 0 && <span className="talk" title="Comments">{item.comments}<span className="said"> comments</span></span>}
      </span>
      <span className="who" title={item.assignee ?? "Nobody"}>
        <Face name={item.assignee} /><span className="said">{item.assignee ? `Assigned to ${item.assignee}` : "Assigned to nobody"}</span>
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
    rangeExtractor: withOne(stop),
  });
  const wanted = rows.findIndex(({ item }) => item !== undefined && item.id === common.want);
  const scroll = (at: number) => virtual.scrollToIndex(at, { align: "auto" });
  useWanted(common.want, wanted, scroll, box);
  const items = useMemo(() => rows.map(({ item }) => item), [rows]);
  useNewest(items, scroll);
  useFollowed(shown, items, scroll);
  return (
    <div className="rows" ref={box} tabIndex={-1}>
      <ul style={{ height: virtual.getTotalSize() }}>
        {virtual.getVirtualItems().map(({ index, key, start }) => {
          const row = rows[index]!;
          const { list, past, items } = row.list;
          return (
            <li key={key} ref={virtual.measureElement} data-index={index} data-list={past ? undefined : list.key} style={{ transform: `translateY(${start}px)` }}>
              {row.item ? <Line item={row.item} {...cardOf(common, row.item)} /> : (
                <h2><ListMark shown={shown} list={list.key} />{list.name} <span className="quiet">{items.length}</span>{past && <PastList name={list.name} />}</h2>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

const Line = memo(function Line({ item, under, address, click, onFocus, start, isOpen, isStop }: CardOf) {
  const { store } = useTeam();
  return (
    <a
      href={address}
      className={item.closed ? "line closed" : "line"}
      data-id={item.id}
      aria-current={isOpen || undefined}
      tabIndex={isStop ? 0 : -1}
      draggable={false}
      onClick={(event) => click(event, item.id)}
      onFocus={() => onFocus(item.id)}
      onPointerEnter={() => rest(() => store.ahead(item.id))}
      onPointerLeave={() => rest()}
      onPointerDown={(event) => start(event, item)}
    >
      <About item={item} under={under} />
      <span className="quiet changed"><When at={item.updated_at} /></span>
    </a>
  );
});

// Drag and drop

/** Where a card would go: into a list, and there beside others where the list is in the board's order. */
interface Aim {
  list: string;
  place?: Spot | undefined;
  /** What is marked for it, and how. */
  mark?: HTMLElement | undefined;
  as: "data-aimed" | "data-above" | "data-below";
}

/**
 * Dragging a card within its list or to another with the mouse or a pen. A finger scrolls, and moves a card from its list's
 * name beside it.
 */
function useDrag(root: React.RefObject<HTMLDivElement | null>, shown: Shown, view: View, all: Column[]) {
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
      let ghost: HTMLElement | undefined;
      let target: Aim | undefined;
      let last = { x, y };
      let frame = 0;
      const aimed = (): Aim | undefined => {
        const { store, shown, view, all } = now.current;
        const under = document.elementFromPoint(last.x, last.y);
        const box = under?.closest<HTMLElement>("[data-list]");
        const list = box?.dataset.list;
        const id = store.now(item.id);
        if (!list || under?.closest<HTMLElement>("[data-id]")?.dataset.id === id) return undefined;
        const isIn = shown.byId.get(id)?.list === list;
        const whole: Aim = { list, mark: isIn ? undefined : box, as: "data-aimed" };
        const items = all.find((column) => column.list.key === list)?.items ?? [];
        const others = items.filter((one) => one.id !== id);
        if (others.length === 0 || whyNot(shown, view, list)) return whole;
        const cards = [...root.current!.querySelectorAll<HTMLElement>(`[data-list="${CSS.escape(list)}"] [data-id]`)]
          .filter(({ dataset }) => dataset.id !== id);
        const next = cards.find((card) => {
          const { top, height } = card.getBoundingClientRect();
          return last.y < top + height / 2;
        });
        const mark = next ?? cards.at(-1);
        const at = others.findIndex((one) => one.id === mark?.dataset.id);
        if (at < 0) return whole;
        const index = next ? at : at + 1;
        // Where it stands already nothing is marked, and nothing is done.
        if (isIn && index === items.findIndex((one) => one.id === id)) return undefined;
        return { list, place: spotAt(others, index), mark, as: next ? "data-above" : "data-below" };
      };
      const aim = () => {
        const next = aimed();
        if (next?.mark !== target?.mark || next?.as !== target?.as) {
          target?.mark?.removeAttribute(target.as);
          next?.mark?.setAttribute(next.as, "");
        }
        target = next;
      };
      // Near an edge what is under it scrolls on.
      const scroll = () => {
        const lists = root.current;
        if (lists) {
          const edges = lists.getBoundingClientRect();
          const by = (at: number, from: number, to: number) => (at < from + 50 ? -14 : at > to - 50 ? 14 : 0);
          lists.scrollLeft += by(last.x, edges.left, edges.right);
          const cards = document.elementFromPoint(last.x, last.y)?.closest<HTMLElement>(".cards, .rows");
          if (cards) {
            const { top, bottom } = cards.getBoundingClientRect();
            cards.scrollTop += by(last.y, top, bottom);
          }
          aim();
        }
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
          frame = requestAnimationFrame(scroll);
        }
        ghost.style.transform = `translate(${box.left + last.x - x}px, ${box.top + last.y - y}px)`;
        aim();
      };
      const end = (drop: boolean) => {
        removeEventListener("pointermove", move);
        removeEventListener("pointerup", up);
        removeEventListener("pointercancel", cancel);
        removeEventListener("keydown", escape, true);
        cancelAnimationFrame(frame);
        document.documentElement.classList.remove("dragging");
        target?.mark?.removeAttribute(target.as);
        if (!ghost) return;
        ghost.remove();
        // The click that ends a drag opens nothing.
        over.current = true;
        setTimeout(() => (over.current = false));
        if (!drop || !target) return;
        const { list, place } = target;
        const { act, store, shown, view } = now.current;
        const id = store.now(item.id);
        if (place) return act({ do: "move", id, list, place });
        if (shown.byId.get(id)?.list !== list) return act({ do: "move", id, list });
        const why = whyNot(shown, view, list);
        if (why) store.say(why.text, why.order);
      };
      const up = () => end(true);
      const cancel = () => end(false);
      const escape = (event: globalThis.KeyboardEvent) => {
        if (event.key !== "Escape" || !ghost) return;
        event.preventDefault();
        event.stopPropagation();
        end(false);
      };
      addEventListener("pointermove", move);
      addEventListener("pointerup", up);
      addEventListener("pointercancel", cancel);
      addEventListener("keydown", escape, true);
    },
    [root],
  );
  const click = (event: React.MouseEvent) => {
    if (!over.current) return;
    event.preventDefault();
    event.stopPropagation();
  };
  return { start, click };
}
