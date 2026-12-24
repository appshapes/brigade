// The roadmap: its open items in order, each with how much of what is under it is finished.

import { useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import type { Item } from "../shapes.ts";
import { above, isFinished } from "../core/view.ts";
import { Empty } from "./bar.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, ListMark, listName, numbered } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useOpenItem, useUi, useWhere } from "./ui.tsx";

export function RoadmapPage(): ReactNode {
  const shown = useShown();
  const { act } = useTeam();
  const ui = useUi();
  const [closed, setClosed] = useState(false);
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
  const open = shown.roadmap.flatMap((id) => shown.byId.get(id) ?? []);
  const past = useMemo(() => shown.items.filter(({ kind, closed }) => kind && closed).reverse(), [shown]);
  const list = useRef<HTMLOListElement>(null);

  /** Drags a roadmap item to another place by its handle. */
  const start = (event: PointerEvent, id: string) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const row = (event.currentTarget as HTMLElement).closest("li")!;
    const from = shown.roadmap.indexOf(id);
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
      const roadmap = shown.roadmap.filter((other) => other !== id);
      roadmap.splice(to, 0, id);
      act({ do: "order", roadmap });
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
      {open.length === 0 && (
        <Empty icon="goal" title="The roadmap is empty">
          <p className="quiet">A roadmap item is a goal with work items under it.</p>
          <button type="button" onClick={() => ui.setOver({ is: "add", roadmap: true })}>Add the first one</button>
        </Empty>
      )}
      <ol className="roadmap" ref={list}>
        {open.map((item, at) => <Goal key={item.id} item={item} under={under.get(item.id) ?? []} place={at + 1} start={start} />)}
      </ol>
      {past.length > 0 && (
        <section>
          <button type="button" aria-expanded={closed} onClick={() => setClosed(!closed)}>{closed ? "Hide" : "Show"} the {past.length} closed</button>
          {closed && <ul className="roadmap">{past.map((item) => <Goal key={item.id} item={item} under={under.get(item.id) ?? []} />)}</ul>}
        </section>
      )}
    </div>
  );
}

function Goal({ item, under, place, start }: { item: Item; under: Item[]; place?: number; start?: (event: PointerEvent, id: string) => void }) {
  const shown = useShown();
  const open = useOpenItem();
  const { item: beside } = useWhere();
  const [wide, setWide] = useState(false);
  const rest = under.filter((one) => !isFinished(shown, one)).reverse();
  const finished = under.length - rest.length;
  const words = under.length === 0 ? "Nothing under it" : `${finished} of ${under.length} finished`;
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
        <span className="in"><ListMark shown={shown} list={item.list} />{item.closed ? "Closed" : listName(shown, item.list)}</span>
        <Face name={item.assignee} /><span className="said">{item.assignee ? `Assigned to ${called(shown, item.assignee)}` : "Assigned to nobody"}</span>
        <span className="far">
          <progress max={Math.max(1, under.length)} value={finished} aria-label={words} />
          <span className="quiet" aria-hidden="true" title={words}>{under.length === 0 ? "–" : `${finished}/${under.length}`}</span>
        </span>
        {rest.length > 0 && (
          <button type="button" className="plain" aria-expanded={wide} onClick={() => setWide(!wide)}>
            <span className="said">{wide ? "Hide" : "Show"} the </span>{rest.length} open<span className="said"> under {item.title}</span><Icon is="next" />
          </button>
        )}
      </div>
      {wide && (
        <ul className="short">
          {rest.map((one) => (
            <li key={one.id}>
              <a href={open.address(one.id)} data-id={one.id} onClick={(event) => open.click(event, one.id)}>
                <ListMark shown={shown} list={one.list} /><span className="number">{numbered(one)}</span> {one.title}
                <span className="said">, {listName(shown, one.list)}</span>
              </a>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}
