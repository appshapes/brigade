// The roadmap: its items in order, each with how what is under it stands, and apart from them what is put off and what ended.

import { useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import type { Item } from "../shapes.ts";
import { above, countsOf, hasEnded, inWords, isWork, reordered } from "../core/view.ts";
import { Empty } from "./bar.tsx";
import { atOf } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, ListMark, listName, numbered, standWord } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useOpenItem, useUi, useWhere } from "./ui.tsx";

export function RoadmapPage(): ReactNode {
  const shown = useShown();
  const { act } = useTeam();
  const ui = useUi();
  const under = useMemo(() => {
    const all = new Map<string, Item[]>();
    for (const item of shown.items) {
      const id = above(shown, item)?.id;
      if (id === undefined) continue;
      const items = all.get(id);
      if (items) items.push(item);
      else all.set(id, [item]);
    }
    return all;
  }, [shown]);
  const all = shown.roadmap.flatMap((id) => shown.byId.get(id) ?? []);
  const open = all.filter(({ stands }) => stands !== "later");
  const later = all.filter(({ stands }) => stands === "later");
  const past = useMemo(() => shown.items.filter((item) => item.kind && hasEnded(item)).reverse(), [shown]);
  const list = useRef<HTMLOListElement>(null);

  /** Drags a roadmap item to another place by its handle. */
  const start = (event: PointerEvent, id: string) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const row = (event.currentTarget as HTMLElement).closest("li")!;
    const ids = open.map((item) => item.id);
    const from = ids.indexOf(id);
    let to = from;
    const y = event.clientY;
    row.classList.add("dragged");
    const rows = () => [...list.current!.children] as HTMLElement[];
    const move = (event: globalThis.PointerEvent) => {
      row.style.transform = `translateY(${event.clientY - y}px)`;
      const others = rows().filter((other) => other !== row);
      const before = others.findIndex((other) => {
        const { top, height } = other.getBoundingClientRect();
        return event.clientY < top + height / 2;
      });
      to = before < 0 ? others.length : before;
      others.forEach((other, at) => other.toggleAttribute("data-before", at === before));
    };
    const end = (event: Event) => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", end);
      removeEventListener("pointercancel", end);
      removeEventListener("keydown", escape, true);
      row.classList.remove("dragged");
      row.style.transform = "";
      for (const other of rows()) other.removeAttribute("data-before");
      if (event.type !== "pointerup" || to === from) return;
      act({ do: "order", roadmap: reordered(shown, id, ids.filter((other) => other !== id)[to]) });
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
  };

  return (
    <div className="page">
      <h1 className="said">Roadmap</h1>
      {all.length === 0 && (
        <Empty icon="goal" title="The roadmap is empty">
          <p className="quiet">A roadmap item is a goal with work items under it.</p>
          <button type="button" onClick={() => ui.setOver({ is: "add", roadmap: true })}>Add the first one</button>
        </Empty>
      )}
      <ol className="roadmap" ref={list}>
        {open.map((item, at) => <Goal key={item.id} item={item} under={under.get(item.id) ?? []} place={at + 1} start={start} />)}
      </ol>
      <Apart name="put off" items={later} under={under} />
      <Apart name="that ended" items={past} under={under} />
    </div>
  );
}

/** Roadmap items that are no work now, folded away under how many there are. */
function Apart({ name, items, under }: { name: string; items: Item[]; under: Map<string, Item[]> }) {
  const [isOpen, setOpen] = useState(false);
  if (items.length === 0) return null;
  return (
    <section>
      <button type="button" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>{isOpen ? "Hide" : "Show"} the {items.length} {name}</button>
      {isOpen && <ul className="roadmap">{items.map((item) => <Goal key={item.id} item={item} under={under.get(item.id) ?? []} />)}</ul>}
    </section>
  );
}

function Goal({ item, under, place, start }: { item: Item; under: Item[]; place?: number; start?: (event: PointerEvent, id: string) => void }) {
  const shown = useShown();
  const open = useOpenItem();
  const { item: beside } = useWhere();
  const [wide, setWide] = useState(false);
  const ui = useUi();
  const counts = countsOf(under);
  // What is over is looked for by who wants it, on the item itself.
  const rest = [...under.filter(isWork), ...under.filter(({ stands }) => stands === "later")];
  const words = under.length === 0 ? "Nothing under it" : inWords(counts);
  const all = under.length - counts.dropped;
  return (
    <li>
      <div className="goal">
        {place !== undefined && <span className="handle" title="Drag it to another place" aria-hidden="true" onPointerDown={(event) => start?.(event, item.id)}>⠿</span>}
        <a
          href={open.address(item.id)} data-id={item.id} aria-current={beside === item.id || undefined}
          onClick={(event) => open.click(event, item.id)}
        >
          <span className="number">{numbered(item)}</span> <span className="title">{item.title}</span>
        </a>
        <span className="in"><ListMark shown={shown} list={item.list} />{standWord(item) ?? listName(shown, item.list)}</span>
        <Face name={item.assignee} /><span className="said">{item.assignee ? `Assigned to ${called(shown, item.assignee)}` : "Assigned to nobody"}</span>
        <span className="far">
          <progress max={Math.max(1, all)} value={counts.done} aria-label={words} />
          {rest.length > 0 ? (
            <button type="button" className="plain" aria-expanded={wide} onClick={() => setWide(!wide)}>
              <span className="said">{wide ? "Hide" : "Show"} what is left under {item.title}: </span>{words}<Icon is="next" />
            </button>
          ) : <span className="quiet" aria-hidden="true">{words}</span>}
        </span>
      </div>
      {isWork(item) && under.length > 0 && counts.lists === 0 && (
        <p className="over-yet">Nothing of it is left on the lists. <button type="button" className="plain" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "state", id: item.id, at: atOf(event) })}>Has it ended?</button></p>
      )}
      {wide && (
        <ul className="short">
          {rest.map((one) => (
            <li key={one.id}>
              <a href={open.address(one.id)} data-id={one.id} onClick={(event) => open.click(event, one.id)}>
                <ListMark shown={shown} list={one.list} /><span className="number">{numbered(one)}</span> {one.title}
                {standWord(one) ? <span className="quiet small how">{standWord(one)}</span> : <span className="said">, {listName(shown, one.list)}</span>}
              </a>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}
