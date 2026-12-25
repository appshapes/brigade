// The roadmap as Now, Next and Later: where each item stands follows from the work under it, and nobody has to say it.

import { useLayoutEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import type { Item } from "../shapes.ts";
import { besideOf, countsOf, inWords, isInProgress, isWork, PART_NAMES, reordered, roadmapOf, type Part, type Roadmap } from "../core/view.ts";
import { useRows } from "./aim.ts";
import { Empty } from "./bar.tsx";
import { atOf } from "./dialog.tsx";
import { useDragRow } from "./drag.ts";
import { Icon } from "./icons.tsx";
import { called, Face, ListMark, listName, numbered, standWord } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useOpenItem, useUi, useWhere } from "./ui.tsx";

const PARTS: { part: Part; says: string; none?: string }[] = [
  { part: "settle", says: "nothing of it is left on the lists" },
  { part: "now", says: "work on it is in progress", none: "Nothing is in progress." },
  { part: "next", says: "in this order", none: "Nothing is planned." },
  { part: "later", says: "put off, and not dropped" },
];

export function RoadmapPage(): ReactNode {
  const shown = useShown();
  const ui = useUi();
  const { under, parts } = roadmapOf(shown);
  const past = useMemo(() => shown.items.filter((item) => item.kind && !isWork(item) && item.stands !== "later").reverse(), [shown]);
  // Those that are opened stay so in whichever part they are next.
  const [wide, setWide] = useState<readonly string[]>([]);
  const shared: Shared = {
    under,
    isWide: (id) => wide.includes(id),
    widen: (id) => setWide(wide.includes(id) ? wide.filter((other) => other !== id) : [...wide, id]),
  };
  const page = useRef<HTMLDivElement>(null);
  const onKeyDown = useRows(page);
  const focused = useRef<string>(undefined);
  // A row that goes to another part is another one there, and the focus would fall off the page with the old one.
  useLayoutEffect(() => {
    if (focused.current === undefined || document.activeElement !== document.body) return;
    const there = [`[data-id="${focused.current}"]`, ".over-yet button", ".goal [data-id]"].map((which) => page.current!.querySelector<HTMLElement>(which));
    there.find((one) => one !== null)?.focus({ preventScroll: true });
  });
  const isEmpty = Object.values(parts).every((items) => items.length === 0);
  return (
    <div
      className="page now-next" ref={page} onKeyDown={onKeyDown}
      onFocus={({ target }) => (focused.current = (target.closest("[data-id]") ?? target.closest("li")?.querySelector("[data-id]"))?.getAttribute("data-id") ?? undefined)}
      // It went elsewhere, or somebody clicked on nothing. When a row goes, nothing else has it; a dialog gives it back.
      onBlur={({ relatedTarget }) => relatedTarget && !relatedTarget.closest("dialog") && (focused.current = undefined)}
      onPointerDown={() => (focused.current = undefined)}
    >
      <h1 className="said">Roadmap</h1>
      {isEmpty ? (
        <Empty icon="goal" title="The roadmap is empty">
          <p className="quiet">A roadmap item is a goal with work items under it.</p>
          <button type="button" onClick={() => ui.setOver({ is: "add", roadmap: true })}>Add the first one</button>
        </Empty>
      ) : PARTS.map(({ part, says, none }) => (parts[part].length > 0 || none) && (
        <section key={part} data-part={part} aria-labelledby={`part-${part}`}>
          <h2 id={`part-${part}`}>{PART_NAMES[part]} <span className="quiet">{parts[part].length > 0 && `${parts[part].length}, ${says}`}</span></h2>
          {parts[part].length > 0 ? <Goals items={parts[part]} {...shared} isOrdered={part !== "later"} /> : <p className="nothing quiet">{none}</p>}
        </section>
      ))}
      <Ended items={past} {...shared} />
    </div>
  );
}

type Shared = Pick<Roadmap, "under"> & { isWide(id: string): boolean; widen(id: string): void };

function Goals({ items, isOrdered, ...shared }: Shared & { items: Item[]; isOrdered: boolean }) {
  const { act, store } = useTeam();
  /** A roadmap item goes to another place among those it stands with once it is let go. */
  const { start, onClickCapture } = useDragRow({
    now: store.now,
    done: (id, before) => {
      const { roadmap } = store.shown!;
      const others = besideOf(store.shown!, id).filter((other) => other !== id);
      const place = before === undefined ? others.length : others.indexOf(before);
      const order = place < 0 ? roadmap : reordered(roadmap, id, others, place);
      if (order.join() !== roadmap.join()) act({ do: "order", roadmap: order }, { moved: id });
    },
  });
  return (
    <ol className="roadmap" data-ordered={isOrdered || undefined} onClickCapture={onClickCapture}>
      {items.map((item) => <Goal key={item.id} item={item} start={isOrdered ? start : undefined} {...shared} />)}
    </ol>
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
  const doing = under.filter((one) => isInProgress(shown, one));
  // What is over is looked for by who wants it, on the item itself.
  const rest = [...under.filter((one) => isWork(one) && !doing.includes(one)), ...under.filter(({ stands }) => stands === "later")];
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
          {!start && item.stands !== "later" && <span className="quiet small how">{standWord(item) ?? listName(shown, item.list)}</span>}
        </a>
        <Face name={item.assignee} /><Whose item={item} />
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
      {doing.length > 0 && <Short name={`In progress under ${item.title}`} items={doing} />}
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
            <ListMark shown={shown} list={one.list} /><span className="number">{numbered(one)}</span> <span className="title">{one.title}</span>
            {standWord(one) ? <span className="quiet small how">{standWord(one)}</span> : <span className="said">, {listName(shown, one.list)}</span>}
            <span className="space" /><Face name={one.assignee} /><Whose item={one} />
          </a>
        </li>
      ))}
    </ul>
  );
}
