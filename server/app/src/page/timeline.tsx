// The timeline, in trial (work item 752): what was written on work items along a day, and on one of them from its beginning.
// It draws what the board says and concludes nothing from it: there is no sum for a person, and no line between two entries.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";
import { Navigate, useNavigate } from "@tanstack/react-router";
import { daysAgo, startOf } from "../core/changed.ts";
import type { Shown } from "../core/store.ts";
import { nameThere, startInTool } from "../core/elsewhere.ts";
import { toolSaid } from "../core/in-step.ts";
import { dayBeside, dayFrom, hoursOf, isComment, isOfEntry, marksOf, rowsOfDay, rowsOfOne, stepIn, timelineView, type Day, type TimelineView } from "../core/timeline.ts";
import { IN_TRIAL, onTrials, trialOf } from "../core/trials.ts";
import type { Item, TrialName, Trials, Written } from "../shapes.ts";
import { useRows } from "./aim.ts";
import { Empty, isPlain, PAGES } from "./bar.tsx";
import { Icon } from "./icons.tsx";
import { called, ItemMark, numbered, signed } from "./looks.tsx";
import { useSide } from "./sidebar.ts";
import { useOwns } from "./owners.tsx";
import { useLastShown, useTeam } from "./team.tsx";
import { useOpenItem, useQuery, useUi, useWhere } from "./ui.tsx";

/** For whom a feature in trial is on, when whoever looks is one of them. */
export function useTrial(name: TrialName): Trials[TrialName] {
  const { team } = useWhere();
  return useSyncExternalStore(onTrials, () => trialOf(team, name));
}

/** Whether the work of another tool can be here, for whoever looks: which tool it is, the server's answer says. */
export function useFollows(): boolean {
  return [useTrial("trello"), useTrial("jira")].some((one) => one !== undefined);
}

const isOf = (one: Written) => (isComment(one) ? "comment" : "change");

/** The clock of a day that is drawn from 00 to 24. */
const clock = (at: string): string => new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
/** `as`: a day that stands alone has its weekday, and is cut short where there is little room. */
function dateOf(at: Date, as?: "long" | "short", month: "long" | "short" = as ?? "long"): string {
  const isThisYear = at.getFullYear() === new Date().getFullYear();
  return at.toLocaleDateString(undefined, { ...(as && { weekday: as }), day: "numeric", month, ...(!isThisYear && { year: "numeric" }) });
}

export function TimelinePage(): ReactNode {
  const { team, item } = useWhere();
  const on = useTrial("timeline");
  // Whoever has it no longer is told so where they are. Whoever never had it was sent a link by somebody who has, and is told nothing of it.
  const had = useRef(false);
  if (on) {
    had.current = true;
    return <Timeline isForSome={on === "some"} />;
  }
  if (had.current) return <NotOn page="timeline" />;
  return item ? <Navigate to="/$team/board/$item" params={{ team, item }} replace /> : <Navigate to="/$team/board" params={{ team }} replace />;
}

/** In place of a page in trial that was turned off for whoever has it open. */
export function NotOn({ page }: { page: "timeline" | "trello" | "jira" }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  const isYours = useOwns();
  // Trello and Jira are on for everybody or for nobody, and the timeline for whom the owner chose.
  const isWhole = page !== "timeline";
  return (
    <div className="page">
      <h1 className="said">{PAGES[page].name}</h1>
      <Empty icon={PAGES[page].icon} title="This page is no longer on for you.">
        <p className="quiet">It is in trial, and {!isYours ? "an owner of your team says who has it" : isWhole ? "you can turn it on again" : "you say who has it"}. Nothing is gone from the board.{isYours && isWhole && ` While it is off, nothing comes from ${PAGES[page].name}.`}</p>
        {isYours && <button type="button" className="first" onClick={() => void navigate({ to: "/$team/people", params: { team }, hash: IN_TRIAL })}>{isWhole ? "To its switch" : "See who has it"}</button>}
        <button type="button" onClick={() => void navigate({ to: "/$team/home", params: { team } })}>To Home</button>
      </Empty>
    </div>
  );
}

/** The day that it is, also when it becomes another one while the page is open. */
function useToday(): string {
  const [today, setToday] = useState(() => daysAgo(0));
  useEffect(() => {
    // A machine that slept through midnight goes on with its timers late, so it is looked at each minute.
    const timer = setInterval(() => setToday(daysAgo(0)), 60_000);
    return () => clearInterval(timer);
  }, []);
  return today;
}

/** The entries of one work item, which is read whole while it is shown. */
function useWritten(day: Day, of: Item | undefined): { written: Written[]; more?: number } | undefined {
  const { store } = useTeam();
  const id = of?.id;
  const from = day.from.getTime();
  useEffect(() => (id === undefined ? store.openedDay(day) : store.opened(id)), [store, id, from]);
  const answer = useSyncExternalStore(store.subscribe, () => (id === undefined ? store.writtenOn(day) : undefined));
  const history = useSyncExternalStore(store.subscribe, () => (id === undefined ? undefined : store.whole(id)?.history));
  return useMemo(() => (id === undefined ? answer : history && { written: history.map((one) => ({ ...one, item: id })) }), [id, answer, history]);
}

function Timeline({ isForSome }: { isForSome: boolean }) {
  const shown = useLastShown();
  const { store } = useTeam();
  const { item: beside, team } = useWhere();
  const search = useQuery();
  const view = useMemo(() => timelineView(search), [search]);
  const navigate = useNavigate();
  const isNarrow = useSide() === "narrow";
  const today = useToday();
  const day = view.day ?? today;
  const along = useMemo(() => dayFrom(day), [day]);
  // On a phone one work item has no drawing: its rows would be a point wide.
  const of = view.of === undefined || isNarrow ? undefined : shown.byId.get(store.now(view.of));
  const answer = useWritten(along, of);
  // What was written a moment ago can be here before its work item is.
  const entries = useMemo(() => answer?.written.filter(({ item }) => shown.byId.has(item)) ?? [], [answer, shown.byId]);
  const goes = (more: { [Name in keyof TimelineView]?: TimelineView[Name] | undefined }) => {
    const search = Object.fromEntries(Object.entries({ ...view, ...more }).filter(([, value]) => value !== undefined)) as never;
    if (beside) void navigate({ to: "/$team/timeline/$item" as "/$team/board/$item", params: { team, item: beside }, search });
    else void navigate({ to: "/$team/timeline" as "/$team/board", params: { team }, search });
  };
  const to = (by: number) => {
    const next = dayBeside(day, by);
    if (next <= today) goes({ day: next === today ? undefined : next });
  };
  const near = beside && !isNarrow ? shown.byId.get(beside) : undefined;
  const isNear = day >= dayBeside(today, -1);
  const opens = useOpens();
  const page = useRef<HTMLDivElement>(null);
  // Before the rows: what was pressed has the focus again, and not the row that it is in.
  const was = useRef(beside);
  useEffect(() => {
    const { current: last } = opens.last;
    // The drawing was narrower beside the panel, and may have gathered the entry into another mark.
    if (was.current && !beside && document.activeElement === document.body && last) (last.isConnected ? last : page.current!.querySelector<HTMLElement>(THE_STOP))?.focus();
    was.current = beside;
  }, [beside]);
  // The button that went to one work item, or back to the day, is gone with that, and the other one stands for it.
  const bar = useRef<HTMLElement>(null);
  const isPressed = useRef(false);
  useLayoutEffect(() => {
    if (isPressed.current) bar.current!.querySelector<HTMLElement>("[data-goes]")?.focus();
    isPressed.current = false;
  }, [of?.id]);
  const onKeyDown = useRows(page);
  const Is = view.as === "list" ? AsList : Drawing;
  return (
    <div className="page timeline" ref={page} onKeyDown={(event) => event.defaultPrevented || onKeyDown(event)}>
      <h1 className="said">Timeline</h1>
      <header className="its-bar" ref={bar}>
        {of ? (
          <>
            <button key="to" data-goes type="button" className="plain" onClick={() => ((isPressed.current = true), goes({ of: undefined }))}><Icon is="back" />The day</button>
            <h2 className="cut"><span className="number">{numbered(of)}</span> {of.title}</h2>
          </>
        ) : (
          <>
            <button key="before" data-goes={near ? undefined : true} type="button" className="quiet-act" aria-label="The day before" title="The day before" onClick={() => to(-1)}><Icon is="back" /></button>
            <h2 className={isNear ? "is-near" : undefined} aria-live="polite">
              {isNear ? <>{day === today ? "Today" : "Yesterday"} <span className="quiet">{dateOf(startOf(day), "long")}</span></> : dateOf(startOf(day), isNarrow ? "short" : "long")}
            </h2>
            <button type="button" className="quiet-act" aria-label="The day after" title="The day after" aria-disabled={day === today} onClick={() => to(1)}><Icon is="next" /></button>
            {near && <button data-goes type="button" className="plain" onClick={() => ((isPressed.current = true), goes({ of: near.id }))}>{numbered(near)} from its beginning</button>}
          </>
        )}
        <span className="space" />
        <span className="either" role="group" aria-label="Show it as">
          <button type="button" aria-pressed={view.as !== "list"} onClick={() => goes({ as: undefined })}>Drawing</button>
          <button type="button" aria-pressed={view.as === "list"} onClick={() => goes({ as: "list" })}>List</button>
        </span>
      </header>
      <p className="quiet small its-words">
        <span className="in-trial">In trial</span>{isForSome && "Only some of the team have this page. "}Each point is a comment or a change on a work item. No point means only that none was written there.
      </p>
      {!answer ? <p className="quiet late" role="status">Reading what was written…</p>
        : entries.length === 0 ? <Empty icon="timeline" title={of ? "Nothing was written on it." : "Nothing was written on a work item this day."} />
        : <Is shown={shown} entries={entries} along={of ? undefined : along} opens={opens} />}
      {!!answer?.more && <p className="quiet small">{answer.more === 1 ? "One entry" : `${answer.more} entries`} from earlier on this day {answer.more === 1 ? "is" : "are"} not shown.</p>}
    </div>
  );
}

interface Opens {
  /** Opens its work item beside the page, at the entry. */
  entry(one: Written, by: HTMLElement): void;
  address(id: string): string;
  /** What opened the last one, for the focus to come back to. */
  last: { current: HTMLElement | undefined };
}
function useOpens(): Opens {
  const open = useOpenItem();
  const { seekEntry } = useUi();
  const last = useRef<HTMLElement>(undefined);
  return {
    address: open.address,
    last,
    entry: ({ item, at, by, by_id }, from) => {
      last.current = from;
      seekEntry({ item, at, ...(by !== undefined && { by }), ...(by_id !== undefined && { by_id }) });
      open.go(item);
    },
  };
}

/** Who wrote it, and in which session. */
const byIn = (shown: Shown) => ({ by, by_id, session, theirs }: Written): string =>
  `${by ? signed(shown, by, by_id, called(shown, by), theirs) : "Somebody"}${session ? ` in ${session}` : theirs ? "" : ", in the app"}`;

interface Shows {
  /** The board that the entries were looked up in: while it is read anew, the store's own has none of their work items. */
  shown: Shown;
  /** The oldest first. */
  entries: Written[];
  /** The day that is shown, and none for one work item over its whole time. */
  along: Day | undefined;
  opens: Opens;
}

interface Tip {
  x: number;
  top: number;
  bottom: number;
  entries: Written[];
}
/** Over the mark, or under it where there is no room above, and never off the page at a side. */
function tipAt({ x, top, bottom }: Tip): string {
  const [half, room, gap] = [170, 130, 6];
  const across = `calc(${Math.max(half, Math.min(innerWidth - half, x))}px - 50%)`;
  return `translate(${across}, ${top < room ? `${bottom + gap}px` : `calc(${top - gap}px - 100%)`})`;
}

/** What the mark says that is pointed at. It is kept beside the drawing, which has some thousand marks on a full day and is not drawn again for it. */
class Hint {
  now: Tip | undefined;
  private readonly listeners = new Set<() => void>();
  says(tip: Tip | undefined): void {
    this.now = tip;
    for (const listener of this.listeners) listener();
  }
  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };
}

/** The room that the name of a day takes, with some after it. */
const DATE = 90;
/** The one mark that the Tab key comes to. */
const THE_STOP = '.mark-at[tabindex="0"]';

/** The entries as marks, one row for each work item along the hours. For one work item: one row for each session, the entries in their order. */
function Drawing({ shown, entries, along, opens }: Shows) {
  const { store } = useTeam();
  const open = useOpenItem();
  const { item: beside } = useWhere();
  const byOf = byIn(shown);
  const axis = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [hint] = useState(() => new Hint());
  const page = useRef<HTMLDivElement>(null);
  /** The focus was on a mark when the drawing got another width, which can gather the entries anew. */
  const wasOnMark = useRef(false);
  const measured = useRef(0);
  // Before it is painted the first time, so that no mark moves.
  useLayoutEffect(() => {
    const measure = () => {
      const { clientWidth } = axis.current!;
      if (clientWidth === measured.current) return;
      measured.current = clientWidth;
      wasOnMark.current = document.activeElement?.matches(".mark-at") === true && page.current!.contains(document.activeElement);
      hint.says(undefined);
      setWidth(clientWidth);
    };
    measure();
    const sees = new ResizeObserver(measure);
    sees.observe(axis.current!);
    return () => sees.disconnect();
  }, []);
  const step = stepIn(width);
  const rows = useMemo(() => (along ? rowsOfDay(entries) : rowsOfOne(entries)), [entries, along]);
  const place = useMemo(() => new Map(entries.map((one, at) => [one, (at + 0.5) / entries.length])), [entries]);
  const marks = useMemo(
    () => new Map(rows.map((row) => [row.key, along ? marksOf(row.entries, along, step) : row.entries.map((one) => ({ at: place.get(one)!, entries: [one] }))])),
    [rows, along, step, place],
  );
  /** Where another day begins among the entries of one work item. */
  const days = useMemo(() => (along ? [] : entries.flatMap(({ at }, nth) => {
    const day = new Date(at);
    return nth === 0 || day.toDateString() !== new Date(entries[nth - 1]!.at).toDateString() ? [{ at: nth / entries.length, day }] : [];
  })), [entries, along]);
  /** The days that have room for their names. The longest first: without its name it would be read as a part of the day before it. */
  const named = useMemo(() => {
    const room = (nth: number) => (days[nth + 1]?.at ?? 1) - days[nth]!.at;
    const has = new Set<number>();
    for (const nth of [...days.keys()].sort((a, b) => room(b) - room(a))) {
      const from = days[nth]!.at * width;
      if ((nth === 0 || from + DATE <= width) && [...has].every((other) => Math.abs(days[other]!.at * width - from) >= DATE)) has.add(nth);
    }
    return days.filter((_, nth) => has.has(nth));
  }, [days, width]);
  const lines = along ? hoursOf(along).slice(0, -1).map(({ at }) => at) : days.slice(1).map(({ at }) => at);

  // One stop for the Tab key among the marks: the one that had the focus last. The arrows go on from there.
  // It is kept as the entry, because another width or a new entry makes other marks.
  const [stop, setStop] = useState<Written>();
  const [theStop, isKept] = useMemo(() => {
    const all = rows.flatMap((row) => marks.get(row.key)!);
    const kept = stop && all.find(({ entries }) => entries.some((one) => one.item === stop.item && one.what === stop.what && isOfEntry(one, stop)));
    return [kept ?? all[0], !!kept];
  }, [rows, marks, stop]);
  useLayoutEffect(() => {
    if (wasOnMark.current && document.activeElement === document.body) page.current!.querySelector<HTMLElement>(THE_STOP)?.focus({ preventScroll: true });
    wasOnMark.current = false;
  }, [width, marks]);
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const way = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [-1, 0], ArrowDown: [1, 0] }[event.key];
    if (event.key === "Escape" && hint.now) return hint.says(undefined), event.preventDefault(), event.stopPropagation();
    if (!way || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    const [down, right] = way as [number, number];
    const now = event.target as HTMLElement;
    const row = now.closest(".its-row");
    if (!row) return;
    const marksIn = (row: Element | null | undefined) => [...(row?.querySelectorAll<HTMLElement>(".mark-at") ?? [])];
    const all = marksIn(row);
    const at = all.indexOf(now);
    // From the name of a row to its marks and back. Up and down from a name is the page's own way from row to row.
    if (at < 0 && !right) return;
    const middle = now.getBoundingClientRect().left;
    const nearest = (to: HTMLElement[]) => to.reduce<HTMLElement | undefined>((a, b) => (a && Math.abs(a.getBoundingClientRect().left - middle) <= Math.abs(b.getBoundingClientRect().left - middle) ? a : b), undefined);
    const next = right ? (all[at + right] ?? (at === 0 && right < 0 ? row.querySelector<HTMLElement>("a.its-name") : undefined)) : nearest(marksIn(down > 0 ? row.nextElementSibling : row.previousElementSibling));
    event.preventDefault();
    next?.focus();
    next?.scrollIntoView({ block: "nearest" });
  };
  // Over the hours the day is said above. One work item has many days, and not each has its name there.
  const timeOf = ({ at }: Written) => (along ? clock(at) : `${dateOf(new Date(at))}, ${clock(at)}`);
  const shows = (at: Element, entries: Written[]) => {
    const { left, top, bottom, width } = at.getBoundingClientRect();
    hint.says({ x: left + width / 2, top, bottom, entries });
  };
  return (
    <div className={along ? "drawn" : "drawn in-order"} ref={page} onKeyDown={onKeyDown} style={{ "--all": entries.length } as CSSProperties}>
      <div className="its-axis" aria-hidden="true">
        <span />
        <div ref={axis}>
          {along
            ? hoursOf(along).map(({ hour, at }) => <span key={at} style={{ "--at": at } as CSSProperties}>{String(hour).padStart(2, "0")}</span>)
            : named.map(({ at, day }) => <span key={at} className="from" style={{ "--at": at } as CSSProperties}>{dateOf(day, undefined, "short")}</span>)}
        </div>
      </div>
      <ul onPointerLeave={() => hint.says(undefined)}>
        {rows.map((row) => {
          const item = shown.byId.get(row.entries[0]!.item)!;
          const { by, by_id, session, theirs } = row.entries[0]!;
          return (
            <li key={row.key} className={along && beside !== undefined && store.now(beside) === item.id ? "its-row is-open" : "its-row"} {...(along && { "data-row": item.id })}>
              {along ? (
                <a className="its-name" data-id={item.id} href={open.address(item.id)} onClick={(event) => ((opens.last.current = undefined), open.click(event, item.id))}>
                  <ItemMark shown={shown} item={item} /><span className="number">{numbered(item)}</span><span className="cut">{item.title}</span>
                </a>
              ) : (
                <span className="its-name"><span className="cut">{session ?? (theirs ? startInTool(theirs.tool) : "In the app")} <span className="quiet">{by ? (theirs ? nameThere(by, theirs, shown.people) : signed(shown, by, by_id, called(shown, by))) : "Somebody"}</span></span></span>
              )}
              <div className="its-line">
                {lines.map((at) => <i key={at} style={{ "--at": at } as CSSProperties} />)}
                {marks.get(row.key)!.map((mark, nth) => {
                  const { at, entries } = mark;
                  const [first, last, count] = [entries[0]!, entries.at(-1)!, entries.length];
                  const says = count > 1 ? `${count} entries, ${clock(first.at)} to ${clock(last.at)}` : `${timeOf(first)}, ${toolSaid(first) ?? `${byOf(first)}: ${first.what}`}`;
                  return (
                    <button
                      key={along ? at : nth} type="button" tabIndex={mark === theStop ? 0 : -1} style={{ "--at": at } as CSSProperties}
                      className="mark-at" data-is={count > 1 ? "several" : isOf(first)} aria-label={`${numbered(item)}, ${says}`}
                      onPointerEnter={(event) => event.pointerType !== "touch" && shows(event.currentTarget, entries)} onPointerLeave={() => hint.says(undefined)}
                      onFocus={(event) => ((mark === theStop && isKept) || setStop(first), event.currentTarget.matches(":focus-visible") && shows(event.currentTarget, entries))} onBlur={() => hint.says(undefined)}
                      onClick={(event) => (hint.says(undefined), opens.entry(first, event.currentTarget))}
                    ><b>{count > 1 && count}</b></button>
                  );
                })}
              </div>
            </li>
          );
        })}
      </ul>
      <p className="its-legend quiet small">
        <span><i className="its-sign" data-is="comment" />a comment</span><span><i className="its-sign" data-is="change" />a change</span>
        {along ? <span><i className="its-sign" data-is="several">3</i>several within {step < 60 ? `${step} minutes` : step === 60 ? "an hour" : `${step / 60} hours`}</span> : <span>in their order, not to scale</span>}
      </p>
      <HintOf hint={hint} line={(one) => <><b>{timeOf(one)}</b> {toolSaid(one) ?? <>{one.what} <span className="quiet">{byOf(one)}</span></>}</>} />
    </div>
  );
}

function HintOf({ hint, line }: { hint: Hint; line: (one: Written) => ReactNode }) {
  const tip = useSyncExternalStore(hint.subscribe, () => hint.now);
  // Where it stood says nothing once the page has moved under it.
  useEffect(() => {
    if (!tip) return;
    const goes = () => hint.says(undefined);
    addEventListener("scroll", goes, true);
    return () => removeEventListener("scroll", goes, true);
  }, [tip, hint]);
  if (!tip) return null;
  return (
    <div className="its-tip" aria-hidden="true" style={{ transform: tipAt(tip) }}>
      {tip.entries.slice(0, 4).map((one, at) => <span key={at}>{line(one)}</span>)}
      {tip.entries.length > 4 && <span className="quiet">and {tip.entries.length - 4} more</span>}
    </div>
  );
}

/** The same entries in words: of a day the latest first, under the hour, and of one work item from its beginning, under the day. */
function AsList({ shown, entries, along, opens }: Shows) {
  const { item: beside } = useWhere();
  const byOf = byIn(shown);
  const groups = useMemo(() => {
    const groups: { name: string; entries: Written[] }[] = [];
    for (const one of along ? entries.toReversed() : entries) {
      const name = along ? `${clock(one.at).slice(0, 2)}:00` : dateOf(new Date(one.at));
      const last = groups.at(-1);
      if (last?.name === name) last.entries.push(one);
      else groups.push({ name, entries: [one] });
    }
    return groups;
  }, [entries, along]);
  return (
    <>
      {groups.map(({ name, entries }, nth) => (
        <section key={nth} className="its-hour">
          <h3>{name}</h3>
          <ul className="lines">
            {entries.map((one, at) => {
              const item = shown.byId.get(one.item)!;
              return (
                <li key={at}>
                  <a data-id={item.id} href={opens.address(item.id)} aria-current={item.id === beside ? "true" : undefined} onClick={(event) => isPlain(event) && (event.preventDefault(), opens.entry(one, event.currentTarget))}>
                    <time dateTime={one.at}>{clock(one.at)}</time><i className="its-sign" data-is={isOf(one)} aria-hidden="true" />
                    <span className="its-words-of">
                      {along && <span className="title"><span className="number">{numbered(item)}</span> {item.title}</span>}
                      <span className={along ? "quiet small" : undefined}>{toolSaid(one) ?? `${byOf(one)}: ${one.what}`}</span>
                    </span>
                  </a>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </>
  );
}
