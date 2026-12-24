// Home: what waits for the person, their own work, what changed, and where the roadmap stands.

import { useEffect, useMemo, useReducer, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { useNavigate } from "@tanstack/react-router";
import type { Comment, Item, ItemWhole } from "../shapes.ts";
import { asked, useAsks } from "./asks.ts";
import { isBy, isSeen, looked, lookedAt, see, waitsIn } from "../core/own.ts";
import { above, isFinished, isOf, written } from "../core/view.ts";
import type { Shown } from "../core/store.ts";
import { Empty, isPlain, useSeen, useWhose } from "./bar.tsx";
import { Icon, type IconName } from "./icons.tsx";
import { called, Face, ListMark, listName, numbered } from "./looks.tsx";
import { useShown, useTeam, When } from "./team.tsx";
import { useOpenItem, useWhere } from "./ui.tsx";

const CHANGED = 10;
const READS = 10;
/** How many of the person's own work items are looked through for a comment that waits, the last changed first. */
const OWN = 50;
const WAITING = 6;
const lastFirst = (a: Item, b: Item): number => (a.updated_at < b.updated_at ? 1 : -1);

/** Reads these whole, side by side, and again whenever one changes. Nothing on the page waits for them. */
function useReads(ids: string[]): void {
  const { store } = useTeam();
  const all = ids.join(" ");
  useEffect(() => {
    const ends = all.split(" ").filter(Boolean).map((id) => store.opened(id));
    return () => ends.forEach((end) => end());
  }, [store, all]);
}

/** The beginning of a text in one line, without its marks. */
const inShort = (text: string): string =>
  text.slice(0, 600).replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/^\s*(#+|[-*]|>|\d+\.)\s+/gm, "").replace(/[*`]+/g, "").replace(/\s+/g, " ").slice(0, 160);

export function HomePage(): ReactNode {
  const shown = useShown();
  const whose = useWhose();
  // When this page was looked at before, and not now: what changed since stays marked while it is open.
  const [since] = useState(() => lookedAt(whose));
  const newest = useRef("");
  newest.current = shown.items.reduce((last, { updated_at }) => (updated_at > last ? updated_at : last), "");
  useEffect(() => {
    // Whichever is earlier, of the last change that was there and of now: a clock that is ahead, here or at a colleague's,
    // would have what comes next count as seen.
    const seen = () => {
      const now = new Date().toISOString();
      looked(whose, newest.current && newest.current < now ? newest.current : now);
    };
    const inSight = () => document.visibilityState === "visible";
    // A page that loads itself anew behind other tabs has shown nobody anything: only what was in sight, or is now, was seen.
    let was = inSight();
    const now = () => {
      if (was || inSight()) seen();
      was = inSight();
    };
    now();
    addEventListener("pagehide", now);
    document.addEventListener("visibilitychange", now);
    return () => {
      now();
      removeEventListener("pagehide", now);
      document.removeEventListener("visibilitychange", now);
    };
  }, [whose]);
  const mine = useMemo(() => shown.items.filter((item) => isOf(item, shown.you) && !item.kind && !isFinished(shown, item)), [shown]);
  const changed = useMemo(() => [...shown.items].sort(lastFirst).slice(0, CHANGED), [shown]);
  const seen = useSeen();
  const { item: beside } = useWhere();
  // The person's own work items in which a comment may wait. A closed one asks nothing of who has never seen it. The one that is
  // open stays for as long as it is.
  const own = useMemo(() => {
    const all = shown.items.filter((item) => isOf(item, shown.you) && item.comments > 0 && (!item.closed || !!seen[item.id]));
    return all.sort(lastFirst).slice(0, OWN).filter((item) => item.id === beside || !isSeen(item, seen[item.id]));
  }, [shown, seen, beside]);
  // The page reads no more texts than these: every line below what waits says who did it.
  const [most, setMost] = useState(READS);
  const reads = [...new Set([...own.slice(0, most), ...changed].map(({ id }) => id))];
  useReads(reads);
  return (
    <div className="page home">
      <h1 className="said">Home</h1>
      <div className="home-parts">
        <div>
          <Waits items={own} seen={seen} beside={beside} most={most} further={() => setMost(most + READS)} />
          <Mine shown={shown} items={mine} />
          <Changed items={changed} since={since} />
        </div>
        <div>
          <Goals shown={shown} />
        </div>
      </div>
    </div>
  );
}

function Part({ name, icon, count, to, all, children }: { name: string; icon: IconName; count?: ReactNode; to?: string; all?: string; children: ReactNode }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  return (
    <section className="part" aria-label={name}>
      <header>
        <Icon is={icon} />
        <h2>{name} {count !== undefined && <span className="quiet">{count}</span>}</h2>
        {to && (
          <a
            href={`/app/${team}/${to}`} className="quiet-link"
            onClick={(event) => {
              if (!isPlain(event)) return;
              event.preventDefault();
              void navigate({ href: `/app/${team}/${to}` });
            }}
          >{all}</a>
        )}
      </header>
      {children}
    </section>
  );
}

/** Only what somebody else is waiting for: nothing stands here when nobody is. */
interface OfWaits {
  items: Item[];
  seen: ReturnType<typeof useSeen>;
  beside: string | undefined;
  /** How many of them are read, and what reads more. */
  most: number;
  further: () => void;
}

function Waits({ items, seen, beside, most, further }: OfWaits) {
  const { store } = useTeam();
  const shown = useShown();
  const { you } = shown;
  const asks = useAsks();
  // The person's own work is under this, and has to be in sight.
  const [whole, setWhole] = useState(false);
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => store.subscribe(again), [store]);
  const whose = useWhose();
  const waited = useRef(new Map<string, Comment>());
  const nothing: ItemWhole[] = [];
  const said = items.slice(0, most).flatMap((item) => {
    const whole = store.whole(item.id);
    if (!whole) return [];
    const last = waitsIn(whole.comments, seen[item.id], you);
    if (last) return [{ item, last }];
    // It was seen the moment it was opened, and its line stays under the pointer until it is closed or answered.
    const had = item.id === beside ? waited.current.get(item.id) : undefined;
    const at = whole.comments.findIndex((one) => one.at === had?.at && one.text === had.text);
    if (had && at >= 0 && !whole.comments.slice(at).some((one) => isBy(one, you))) return [{ item, last: had }];
    nothing.push(whole);
    return [];
  });
  useEffect(() => {
    waited.current = new Map(said.map(({ item, last }) => [item.id, last]));
    // One in which nothing waits is not read again until it changes.
    see(whose, nothing, store.isAsRead);
  });
  const unread = items.slice(most).filter(({ id }) => id !== beside).length;
  if (asks + said.length === 0) return null;
  return (
    <Part name="Waits for you" icon="empty" count={asks + said.length}>
      <ul className="lines">
        {asks > 0 && <Ask asks={asks} />}
        {(whole ? said : said.slice(0, WAITING)).map(({ item, last }) => (
          <Row key={item.id} item={item}>
            <Face name={last.by} />
            <span className="change">
              <span className="title"><span className="number">{numbered(item)}</span> {item.title}</span>
              <span className="quiet small cut"><b>{called(shown, last.by) ?? "Somebody"}</b> “{inShort(last.text)}”</span>
            </span>
            <span className="quiet small end"><When at={last.at} /></span>
          </Row>
        ))}
        {!whole && said.length > WAITING && (
          <li><button type="button" className="plain more" onClick={() => setWhole(true)}>Show {said.length - WAITING} more<Icon is="open" /></button></li>
        )}
        {(whole || said.length <= WAITING) && unread > 0 && (
          <li><button type="button" className="plain more" onClick={() => (setWhole(true), further())}>Look through {unread} more of your work items<Icon is="open" /></button></li>
        )}
      </ul>
    </Part>
  );
}

function Ask({ asks }: { asks: number }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  return (
    <li>
      <a href={`/app/${team}/people`} onClick={(event) => isPlain(event) && (event.preventDefault(), void navigate({ to: "/$team/people", params: { team } }))}>
        <Icon is="people" /><span className="title">{asked(asks)}</span><span className="end"><Icon is="next" /></span>
      </a>
    </li>
  );
}

const MINE = 8;

/** The person's own work, what is furthest along first: that is what they are at. */
function Mine({ shown, items }: { shown: Shown; items: Item[] }) {
  const lists = shown.lists.filter(({ key }) => items.some(({ list }) => list === key)).reverse();
  const past = items.filter(({ list }) => !shown.lists.some(({ key }) => key === list));
  const inLists = [...lists.flatMap(({ key }) => items.filter(({ list }) => list === key).sort((a, b) => (a.place < b.place ? -1 : 1))), ...past];
  return (
    <Part name="Your work" icon="mine" count={items.length} to={`board${written({ assignee: shown.you })}`} all="On the board">
      {items.length === 0 ? <Empty icon="check" title="Nothing is assigned to you"><p className="quiet">What somebody assigns to you stands here.</p></Empty> : (
        <ul className="lines">
          {inLists.slice(0, MINE).map((item) => (
            <Row key={item.id} item={item}>
              <ListMark shown={shown} list={item.list} /><span className="number">{numbered(item)}</span><span className="title">{item.title}</span>
              <span className="quiet small end">{listName(shown, item.list)}</span>
            </Row>
          ))}
          {items.length > MINE && <li className="quiet small more">{items.length - MINE} more on the board</li>}
        </ul>
      )}
    </Part>
  );
}

function Row({ item, children, fresh }: { item: Item; children: ReactNode; fresh?: boolean }) {
  const open = useOpenItem();
  const { store } = useTeam();
  const { item: beside } = useWhere();
  return (
    <li>
      <a
        href={open.address(item.id)} data-id={item.id} className={fresh ? "fresh" : undefined} aria-current={beside === item.id || undefined}
        onClick={(event) => open.click(event, item.id)} onPointerEnter={() => store.ahead(item.id)}
      >{children}</a>
    </li>
  );
}

/** What changed last, one line for each work item. Those that changed since the last look are marked. */
function Changed({ items, since }: { items: Item[]; since: string | undefined }) {
  const { store } = useTeam();
  const { you } = useShown();
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => store.subscribe(again), [store]);
  // What the person did is nothing new to them, but what a session of theirs did is. Who it was is known once it is read.
  const isFresh = (item: Item) => {
    const last = store.whole(item.id)?.history.at(-1);
    return since !== undefined && item.updated_at > since && !!last && !isBy(last, you);
  };
  const fresh = items.filter(isFresh).length;
  return (
    <Part name="What changed" icon="comment" count={fresh > 0 ? `${fresh}${fresh === CHANGED ? " or more" : ""} since you last looked` : undefined} to="board?sort=changed&state=all" all="All of it">
      {items.length === 0 ? <Empty icon="empty" title="The board is empty"><p className="quiet">Add the first work item with C.</p></Empty> : (
        <ul className="lines changes">{items.map((item) => <Change key={item.id} item={item} fresh={isFresh(item)} />)}</ul>
      )}
    </Part>
  );
}

function Change({ item, fresh }: { item: Item; fresh: boolean }) {
  // The line stands with what the board says; who did what comes when it is read.
  const { store } = useTeam();
  const shown = useShown();
  const whole = useSyncExternalStore(store.subscribe, () => store.whole(item.id));
  const last = whole?.history.at(-1);
  const comment = whole?.comments.at(-1);
  const what = last && (last.what === "commented" && comment ? `“${inShort(comment.text)}”` : last.what);
  return (
    <Row item={item} fresh={fresh}>
      <Face name={last?.by} />
      <span className="change">
        <span className="title"><span className="number">{numbered(item)}</span> {item.title}</span>
        <span className="quiet small cut">{last ? <><b>{called(shown, last.by) ?? "Somebody"}</b> {what}</> : whole === undefined ? " " : ""}</span>
      </span>
      {fresh && <span className="fresh-dot"><span className="said">new</span></span>}
      <span className="quiet small end"><When at={item.updated_at} /></span>
    </Row>
  );
}

const GOALS = 8;

function Goals({ shown }: { shown: Shown }) {
  const under = useMemo(() => {
    const all = new Map<string, { all: number; finished: number }>();
    for (const item of shown.items) {
      const id = above(shown, item)?.id;
      if (id === undefined) continue;
      const count = all.get(id) ?? { all: 0, finished: 0 };
      count.all += 1;
      if (isFinished(shown, item)) count.finished += 1;
      all.set(id, count);
    }
    return all;
  }, [shown]);
  const goals = shown.roadmap.flatMap((id) => shown.byId.get(id) ?? []);
  return (
    <Part name="Roadmap" icon="goal" count={goals.length} to="roadmap" all="All of it">
      {goals.length === 0 ? <Empty icon="goal" title="The roadmap is empty"><p className="quiet">A roadmap item is a goal with work items under it.</p></Empty> : (
        <ul className="lines goals">
          {goals.slice(0, GOALS).map((item) => {
            const { all, finished } = under.get(item.id) ?? { all: 0, finished: 0 };
            return (
              <Row key={item.id} item={item}>
                <span className="title">{item.title}</span>
                <span className="far">
                  <progress max={Math.max(1, all)} value={finished} aria-label={`${finished} of ${all} finished`} />
                  <span className="quiet small" aria-hidden="true">{finished}/{all}</span>
                </span>
              </Row>
            );
          })}
        </ul>
      )}
    </Part>
  );
}
