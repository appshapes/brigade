// The roadmap as Now, Next and Later: where each item stands follows from the work under it, and nobody has to say it.

import { useLayoutEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { useNavigate } from "@tanstack/react-router";
import type { Item } from "../shapes.ts";
import type { Shown } from "../core/store.ts";
import { listed, releaseName } from "../core/project.ts";
import { above, besideOf, countsOf, goesOutIn, inWords, isInProgress, isUrgent, isWork, PART_NAMES, reordered, roadmapOf, urgentFirst, type Part, type Roadmap } from "../core/view.ts";
import { useRows } from "./aim.ts";
import { Empty } from "./bar.tsx";
import { atOf } from "./dialog.tsx";
import { useDragRow } from "./drag.ts";
import { Icon } from "./icons.tsx";
import { called, Face, ItemMark, listName, numbered, standWord, Title, whereWord } from "./looks.tsx";
import { useProject } from "./project.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useOpenItem, useQuery, useUi, useWhere } from "./ui.tsx";

const PARTS: { part: Part; says: string; none?: string }[] = [
  { part: "settle", says: "with nothing left on the lists" },
  { part: "now", says: "with work in progress", none: "Nothing is in progress." },
  { part: "next", says: "in this order", none: "Nothing is planned." },
  { part: "later", says: "put off, and not dropped" },
];

/** What had the focus last on the roadmap, and where the roadmap item stood that it is or is under. */
interface Focused {
  id: string;
  /** It was "Has it ended?", and not the row. */
  isAsked: boolean;
  part?: Part | undefined;
  at?: number;
  /** Whether this tab's own act took it off the page. */
  isOwn?: boolean;
}

/** How one stands that has gone from where it was, as a part of a sentence. */
function nowIs(shown: Shown, item: Item, goal: Item | undefined): string {
  // It leaves the roadmap of one project alone.
  if (isWork(item) && item.kind) return `in ${shown.projects?.find(({ id }) => id === item.in_project)?.name ?? "no project"}`;
  if (isWork(item)) return goal ? `in ${listName(shown, item.list)}` : "under no roadmap item";
  if (item.stands === "later" && goal?.stands === "later" && item.state !== "later") return `put off with ${numbered(goal)} ${goal.title}`;
  return { done: "done", dropped: "dropped", later: "put off", ended: "ended" }[item.stands as Exclude<Item["stands"], "lists">];
}

export function RoadmapPage(): ReactNode {
  const shown = useShown();
  const { store } = useTeam();
  const ui = useUi();
  const { project: of } = useQuery();
  const only = shown.projects?.find(({ id }) => id === of);
  const whole = useProject(only?.id);
  const isOf = (item: Item) => !only || item.in_project === only.id;
  const { under, parts: all } = roadmapOf(shown);
  const parts = Object.fromEntries(Object.entries(all).map(([part, items]) => [part, items.filter(isOf)])) as Roadmap["parts"];
  const past = useMemo(() => shown.items.filter((item) => item.kind && !isWork(item) && item.stands !== "later" && isOf(item)).reverse(), [shown, only?.id]);
  // Those that are opened stay so in whichever part they are next.
  const [wide, setWide] = useState<readonly string[]>([]);
  const shared: Shared = {
    under,
    of: (item) => {
      if (!shown.projects?.length) return undefined;
      const serves = only && item.serves?.flatMap((id) => whole?.requirements.find((one) => one.id === id)?.label ?? []).join(", ");
      const release = listed(goesOutIn(shown, item)?.releases.filter(({ published }) => !published).map(releaseName) ?? []);
      return only
        ? [release, serves && `for ${serves}`].filter(Boolean).join(", ")
        : [shown.projects.find(({ id }) => id === item.in_project)?.name ?? "No project", release].filter(Boolean).join(" ");
    },
    isWide: (id) => wide.includes(id),
    widen: (id) => setWide(wide.includes(id) ? wide.filter((other) => other !== id) : [...wide, id]),
  };
  const page = useRef<HTMLDivElement>(null);
  const onKeyDown = useRows(page);
  const focused = useRef<Focused>(undefined);
  // A row that goes to another part is another one there, and the focus would fall off the page with the old one.
  useLayoutEffect(() => {
    const had = focused.current;
    if (!had) return;
    const rowOf = (id: string) => page.current!.querySelector<HTMLElement>(`[data-id="${id}"]`);
    const take = (row: HTMLElement | null | undefined) => document.activeElement === document.body && row?.focus({ preventScroll: true });
    const id = store.now(had.id);
    const item = shown.byId.get(id);
    const goal = item && !item.kind ? above(shown, item) : undefined;
    const row = rowOf(id);
    if (row) {
      const stands = (Object.keys(parts) as Part[]).find((part) => parts[part].some((one) => one.id === (goal?.id ?? id)));
      focused.current = { id, isAsked: had.isAsked, part: stands, at: stands ? parts[stands].findIndex((one) => one.id === (goal?.id ?? id)) : 0 };
      return void take(row);
    }
    // Somebody else took it away. Whoever is about to press a key means that one and not the next, so nothing has the focus.
    had.isOwn ??= store.isSending(id);
    if (!had.isOwn) {
      focused.current = undefined;
      if (item) store.say(`${numbered(item)} ${item.title} is ${nowIs(shown, item, goal)} now.`, false);
      return;
    }
    const over = goal && rowOf(goal.id);
    // What is left of it is folded away: it stays in sight, for whoever goes on with it.
    if (over && (isWork(item!) || item!.stands === "later")) return setWide((wide) => (wide.includes(goal.id) ? wide : [...wide, goal.id]));
    if (over) return void take(over);
    if (!had.part) return;
    // The next one where it stood, or what is nearest to that.
    const all = Object.values(parts).flat();
    const here = parts[had.part];
    const start = PARTS.slice(0, PARTS.findIndex(({ part }) => part === had.part)).reduce((sum, { part }) => sum + parts[part].length, 0);
    const next = here.length > 0 ? here[Math.min(had.at!, here.length - 1)] : (all[start] ?? all[start - 1]);
    const there = next && rowOf(next.id);
    take((had.isAsked && there?.closest("li")?.querySelector<HTMLElement>(".over-yet button")) || there);
  });
  const isEmpty = Object.values(parts).every((items) => items.length === 0);
  return (
    <div
      className="page now-next" ref={page} onKeyDown={onKeyDown}
      onFocus={({ target }) => {
        const id = (target.closest("[data-id]") ?? target.closest("li")?.querySelector("[data-id]"))?.getAttribute("data-id");
        focused.current = id ? { id, isAsked: !!target.closest(".over-yet") } : undefined;
      }}
      // It went elsewhere, to the page itself when somebody clicks on nothing. When a row goes, nothing else has it; a dialog gives it back.
      onBlur={({ relatedTarget }) => relatedTarget && !relatedTarget.closest("dialog") && (focused.current = undefined)}
    >
      <h1 className="said">Roadmap</h1>
      {!!shown.projects?.length && <ByProject of={only?.id} />}
      {isEmpty && only ? <p className="nothing quiet">Nothing of {only.name} is to come.</p> : isEmpty ? (
        <Empty icon="goal" title="Where is the team going?">
          <p className="quiet">Goals stand here, each with the work that gets it done under it, so that anybody can see how far it is. “The winter timetable is out” would be one.</p>
          <button type="button" className="first" onClick={() => ui.setOver({ is: "add", roadmap: true })}>Add the first goal</button>
        </Empty>
      ) : PARTS.map(({ part, says, none }) => (parts[part].length > 0 || none) && (
        <section key={part} data-part={part} aria-labelledby={`part-${part}`}>
          <h2 id={`part-${part}`}>{PART_NAMES[part]} <span className="quiet">{parts[part].length > 0 && `${parts[part].length}, ${says}`}</span></h2>
          {parts[part].length > 0 ? <Goals items={parts[part]} {...shared} isOrdered={part !== "later"} only={only?.id} /> : <p className="nothing quiet">{none}</p>}
        </section>
      ))}
      <Ended items={past} {...shared} />
    </div>
  );
}

type Shared = Pick<Roadmap, "under"> & { of(item: Item): string | undefined; isWide(id: string): boolean; widen(id: string): void };

function Goals({ items, isOrdered, only, ...shared }: Shared & { items: Item[]; isOrdered: boolean; only: string | undefined }) {
  const { act, store } = useTeam();
  /** A roadmap item goes to another place among those it stands with once it is let go. */
  const { start, onClickCapture } = useDragRow({
    now: store.now,
    done: (id, before) => {
      const { roadmap } = store.shown!;
      const others = besideOf(store.shown!, id, only).filter((other) => other !== id);
      const place = before === undefined ? others.length : others.indexOf(before);
      const order = place < 0 ? roadmap : reordered(roadmap, id, others, place);
      if (order.join() !== roadmap.join()) act({ do: "order", roadmap: order }, { moved: id, project: only });
    },
  });
  return (
    <ol className="roadmap" data-ordered={isOrdered || undefined} onClickCapture={onClickCapture}>
      {items.map((item) => <Goal key={item.id} item={item} start={isOrdered ? start : undefined} {...shared} />)}
    </ol>
  );
}

/** Whether the roadmap is the team's or one project's. */
function ByProject({ of }: { of: string | undefined }) {
  const { projects = [] } = useShown();
  const { team } = useWhere();
  const navigate = useNavigate();
  const go = (project?: string) => () => void navigate({ to: "/$team/roadmap", params: { team }, search: project ? { project } : {} });
  return (
    <div><div className="either" role="group" aria-label="Project">
      <button type="button" aria-pressed={!of} onClick={go()}>All</button>
      {projects.map(({ id, name }) => <button key={id} type="button" aria-pressed={of === id} onClick={go(id)}>{name}</button>)}
    </div></div>
  );
}

/** The roadmap items that ended, folded away under how many there are. */
function Ended({ items, ...shared }: Shared & { items: Item[] }) {
  const [isOpen, setOpen] = useState(false);
  if (items.length === 0) return null;
  return (
    <section>
      <button type="button" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>{isOpen ? "Hide" : "Show"} the {items.length} that ended</button>
      {isOpen && <ul className="roadmap">{items.map((item) => <Goal key={item.id} item={item} {...shared} />)}</ul>}
    </section>
  );
}

function Goal({ item, start, ...shared }: Shared & { item: Item; start?: ((event: PointerEvent) => void) | undefined }) {
  const shown = useShown();
  const open = useOpenItem();
  const { item: beside } = useWhere();
  const wide = shared.isWide(item.id);
  const under = shared.under.get(item.id) ?? [];
  const ui = useUi();
  const counts = countsOf(under);
  // Urgent work is shown before anybody has begun it: folded away, nobody would see that it is.
  const first = urgentFirst(under.filter((one) => isInProgress(shown, one) || (isWork(one) && isUrgent(one))));
  // What is over is looked for by who wants it, on the item itself.
  const rest = [...under.filter((one) => isWork(one) && !first.includes(one)), ...under.filter(({ stands }) => stands === "later")];
  const words = under.length === 0 ? "Nothing under it" : inWords(counts);
  const all = under.length - counts.dropped;
  return (
    <li>
      <div className="goal" data-row={item.id} onPointerDown={start}>
        {start ? <span className="handle" title="Drag it to another place" aria-hidden="true">⠿</span> : <span className="handle" />}
        <a
          href={open.address(item.id)} data-id={item.id} aria-current={beside === item.id || undefined} draggable={false}
          onClick={(event) => open.click(event, item.id)}
        >
          <span className="number">{numbered(item)}</span> <span className="title">{item.title}</span>
          {shared.of(item) && <span className="quiet small whose">{shared.of(item)}</span>}
          {!start && item.stands !== "later" && <span className="quiet small how">{standWord(item) ?? whereWord(shown, item)}</span>}
        </a>
        <Face name={item.assignee} id={item.assignee_id} /><Whose item={item} />
        <span className="far">
          <progress max={Math.max(1, all)} value={counts.done} aria-label={words} />
          {rest.length > 0 ? (
            <button type="button" className="plain" aria-expanded={wide} onClick={() => shared.widen(item.id)}>
              <span className="said">{wide ? "Hide" : "Show"} what is left under {item.title}: </span>{words}<Icon is="next" />
            </button>
          ) : <span className="quiet" aria-hidden="true">{words}</span>}
        </span>
      </div>
      {isWork(item) && under.length > 0 && counts.lists === 0 && (
        <p className="over-yet"><button type="button" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "state", id: item.id, at: atOf(event) })}>Has it ended?</button></p>
      )}
      {first.length > 0 && <Short name={`${first.some(isUrgent) ? "Urgent or in progress" : "In progress"} under ${item.title}`} items={first} />}
      {wide && <Short name={`What else is left under ${item.title}`} items={rest} />}
    </li>
  );
}

/** Who has it, for whoever does not see the face. */
function Whose({ item: { assignee } }: { item: Item }) {
  const shown = useShown();
  return <span className="said">, assigned to {assignee ? called(shown, assignee) : "nobody"}</span>;
}

/** Work items under a roadmap item, a line each. */
function Short({ name, items }: { name: string; items: Item[] }) {
  const shown = useShown();
  const open = useOpenItem();
  return (
    <ul className="short" aria-label={name}>
      {items.map((one) => (
        <li key={one.id}>
          <a href={open.address(one.id)} data-id={one.id} onClick={(event) => open.click(event, one.id)}>
            <ItemMark shown={shown} item={one} /><span className="number">{numbered(one)}</span> <Title item={one}>{one.title}</Title>
            {standWord(one) ? <span className="quiet small how">{standWord(one)}</span> : <span className="said">, {listName(shown, one.list)}</span>}
            <span className="space" /><Face name={one.assignee} id={one.assignee_id} /><Whose item={one} />
          </a>
        </li>
      ))}
    </ul>
  );
}
