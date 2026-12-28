// Several work items at once: the box that chooses one, the one at a list's head that chooses all of it, and what can be done to
// those that are chosen. There is no mode: a press on a card opens it, whatever is chosen.

import { useEffect, useMemo, useSyncExternalStore, type ChangeEvent, type MouseEvent } from "react";
import type { Item } from "../shapes.ts";
import type { Store } from "../core/store.ts";
import { canBe, manyItems, type Deed } from "../core/several.ts";
import { columns, NONE, type Column, type View } from "../core/view.ts";
import { isInSight } from "./aim.ts";
import { Keys } from "./commands.tsx";
import { atOf, Pick, type At, type Option } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { numbered } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useUi, useView, type DeedOf } from "./ui.tsx";

/** On a narrow screen there is no room for a box beside each, nor for what is done to several. */
const wide = matchMedia("(min-width: 761px)");
export const isWide = (): boolean => wide.matches;
export function useWide(): boolean {
  return useSyncExternalStore((listener) => {
    wide.addEventListener("change", listener);
    return () => wide.removeEventListener("change", listener);
  }, isWide);
}

/** Whether something can be chosen now, and done to what is: the lists have the room for it, and somebody sees them. */
export const canChoose = (): boolean => isWide() && isInSight(document.querySelector(".board"));

/** Those that are chosen of what the board shows now, in the order of the page. Where nobody sees them it is as if none were. */
export const chosenOn = (store: Store, view: View): Item[] => (canChoose() && store.choice.all().size > 0 ? store.choice.among(columns(store.shown!, view)) : []);

/** The same for the page, which lets go of what it does not show any more. Behind an open work item they stay chosen, for when it is closed. */
export function useChosen(all: Column[]): Item[] {
  const { choice } = useTeam().store;
  const isWide = useWide();
  const ids = useSyncExternalStore(choice.subscribe, choice.all);
  useEffect(() => (isWide ? choice.settle(all) : choice.letGo()), [choice, all, ids, isWide]);
  return useMemo(() => (isWide ? choice.among(all) : []), [choice, all, ids, isWide]);
}

/** The focus stays where it is: what the keys do next is done from a card, and not from a box. */
const stay = (event: MouseEvent) => event.preventDefault();

/** `choose` is told whether it is to be a run, from the last one that was chosen to this one. */
export function Box({ item, isChosen, choose }: { item: Item; isChosen: boolean; choose: (id: string, isRun: boolean) => void }) {
  const name = `Choose ${numbered(item)}`;
  const change = ({ nativeEvent }: ChangeEvent) => choose(item.id, (nativeEvent as unknown as MouseEvent).shiftKey);
  return <input type="checkbox" className="pick" data-row={item.id} tabIndex={-1} aria-label={name} title={`${name} (Space)`} checked={isChosen} onMouseDown={stay} onChange={change} />;
}

/** The box of a whole list: every work item of it that the filters leave, drawn or not. */
export function BoxOfAll({ column: { list, items }, chosen }: { column: Column; chosen: ReadonlySet<string> }) {
  const { choice } = useTeam().store;
  const isWide = useWide();
  const count = useMemo(() => (chosen.size === 0 ? 0 : items.filter(({ id }) => chosen.has(id)).length), [items, chosen]);
  if (!isWide || items.length === 0) return null;
  const name = `Choose all ${items.length} in ${list.name}`;
  return (
    <input
      type="checkbox" className="pick of-list" aria-label={name} title={name} checked={count === items.length} ref={(box) => void (box && (box.indeterminate = count > 0 && count < items.length))}
      onMouseDown={stay} onChange={() => choice.turnAll(items)}
    />
  );
}

export const DEEDS: { what: DeedOf; name: string; keys: string }[] = [
  { what: "end", name: "Close", keys: "x" },
  { what: "move", name: "Move", keys: "s" },
  { what: "assign", name: "Assign", keys: "a" },
  { what: "put", name: "Put under", keys: "p" },
];

/** Above the whole of the bar, and not only above the button in it. */
const overBar = (event: MouseEvent): At => ({ ...atOf(event), top: event.currentTarget.closest(".several")!.getBoundingClientRect().top - 3 });

/** How many are chosen, and what can be done to them. */
export function Bar({ count }: { count: number }) {
  const { choice } = useTeam().store;
  const ui = useUi();
  return (
    <>
      {/* It is there before anything is chosen: what comes with its words in it is not read out everywhere. */}
      <p className="said" role="status">{count > 0 && `${count} chosen`}</p>
      {count > 0 && (
        <div className="several" role="group" aria-label={`The ${count} chosen`} onMouseDown={stay}>
          <b>{count} chosen</b>
          <button type="button" className="quiet-act" aria-label="Let go" title="Let go (Esc)" onClick={() => choice.letGo()}><Icon is="close" /></button>
          <span className="bound" />
          {DEEDS.map(({ what, name, keys }) => (
            <button key={what} type="button" className="plain" aria-haspopup="dialog" title={`${name} (${keys.toUpperCase()})`} onClick={(event) => ui.setOver({ is: "several", what, at: overBar(event) })}>{what === "end" && <Icon is="check" />}{name}</button>
          ))}
        </div>
      )}
    </>
  );
}

/** What is to be done to all that are chosen, by the picker that does it to one. */
export function Several({ what, at, close, options }: {
  what: DeedOf; at?: At | undefined; close: () => void; options: Record<"list" | "assignee" | "roadmap" | "ends", Option[]> & { none: Option; open: Option };
}) {
  const { store, actOnAll } = useTeam();
  const shown = useShown();
  const view = useView();
  const chosen = useMemo(() => chosenOn(store, view), [store, shown, view]);
  const count = chosen.length;
  // Others may have taken all of them away meanwhile.
  useEffect(() => {
    if (count === 0) close();
  }, [count]);
  if (count === 0) return null;
  const act = (deed: Deed) => actOnAll(deed, chosen.map(({ id }) => id));
  const items = manyItems(count);
  const { keys } = DEEDS.find((one) => one.what === what)!;
  const common = { at, close, keys: <Keys keys={keys} /> };
  const label = (text: string) => ({ label: text, about: text });
  switch (what) {
    case "move":
      return <Pick {...common} {...label(`Move ${items} to a list`)} hint="Move to…" digits options={options.list} pick={(list) => act({ do: "move", list })} />;
    case "assign":
      return <Pick {...common} {...label(`Assign ${items} to somebody`)} hint="Assign to…" digits options={[...options.assignee, options.none]} pick={(key) => act({ do: "assign", to: key === NONE ? null : { person_id: key } })} />;
    case "put":
      return <Pick {...common} {...label(`Put ${items} under a roadmap item`)} hint="Put under…" options={[...options.roadmap, { key: NONE, name: "None" }]} pick={(key) => act({ do: "put", roadmap: key === NONE ? null : key })} />;
    case "end": {
      const can = canBe(chosen);
      return (
        <Pick
          {...common} {...label(can.closed ? `Close ${items}` : `Open ${items} again`)} hint={can.closed ? "Done, dropped or later?" : "Open again?"} digits
          options={[...(can.closed ? options.ends : []), ...(can.opened ? [options.open] : [])]} pick={(is) => act({ do: "state", is: is as "done" })}
        />
      );
    }
  }
}
