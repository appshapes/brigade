// The small marks that say what something is at a glance. Each has its word beside it or in its name.

import { createContext, useContext, type ReactNode } from "react";
import { called, isUnsure, NOT_CONFIRMED, signed } from "../core/called.ts";
import { faceHue, hashed } from "../core/faces.ts";
import type { Item, List, Person, Theirs, Wait } from "../shapes.ts";
import { nameOf, releaseWords } from "../core/acts.ts";
import { nameThere, personThere, toolName } from "../core/elsewhere.ts";
import { hueOf } from "../core/look.ts";
import { listed, releaseName } from "../core/project.ts";
import type { Shown } from "../core/store.ts";
import { above, hasEnded, isAsked, isLost, isUrgent, PART_NAMES, partOf, personNow, releaseOf, waitsOf } from "../core/view.ts";
import { Icon } from "./icons.tsx";

export { called, signed };

/** A colour that is always the same for one text. */
export const hue = (text: string): number => hashed(text) % 360;

/** The people of the board, for the colours of their faces. */
export const PeopleContext = createContext<readonly Person[]>([]);

const Card = ({ is, children, ...drawn }: { is: string; fill?: string; strokeDasharray?: string | undefined; children: ReactNode }) => (
  <svg className={is} viewBox="0 0 16 16" aria-hidden="true" fill="none">
    <rect x="2.25" y="1.75" width="11.5" height="12.5" rx="3" strokeWidth="1.5" stroke="currentColor" {...drawn} />
    {children}
  </svg>
);
const Finished = () => <Card is="mark finished" fill="currentColor"><path d="m5.1 8.3 2.05 2.05 3.8-4.3" className="tick-of" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" /></Card>;

/** The sign of what nobody has to do now, which is the sign of its word: done, dropped, put off, or ended with nobody saying how. */
export function OverMark({ stands }: { stands: Item["stands"] }) {
  if (stands === "done") return <Finished />;
  if (stands === "dropped" || stands === "later") return <Icon is={stands === "dropped" ? "close" : "waits"} isMark />;
  return <Card is="mark"><path d="M5.25 8h5.5" strokeWidth="1.6" strokeLinecap="round" stroke="currentColor" /></Card>;
}

/** How far along a list is: a card that fills, empty for the first list, and full with a tick for finished work. */
export function ListMark({ shown, list }: { shown: Pick<Shown, "lists" | "finished_list">; list: string }) {
  if (list === shown.finished_list) return <Finished />;
  const at = shown.lists.findIndex(({ key }) => key === list);
  const end = shown.lists.findIndex(({ key }) => key === shown.finished_list);
  const part = at < 0 ? 0 : Math.max(0, Math.min(0.85, at / Math.max(1, end < 0 ? shown.lists.length : end)));
  const high = 8 * part;
  return (
    <Card is={part >= 0.4 ? "mark under-way" : "mark"} strokeDasharray={at < 0 ? "2.5 2" : undefined}>
      {part > 0 && <rect x="4.5" y={12 - high} width="7" height={high} rx="1" fill="currentColor" />}
    </Card>
  );
}

function known(shown: Shown, name: string | undefined, id: string | undefined): string | undefined {
  const label = id === undefined ? undefined : shown.people.find((person) => person.id === personNow(shown, id) && person.name === name)?.named?.label;
  return name && label && label.toLowerCase() !== name.toLowerCase() ? `${name} (${label})` : called(shown, name);
}

/**
 * Somebody where a line says whose word something is. A name can be anything, so for one who was given theirs the label they go by
 * stands beside it, and it is said of one whom the owner has not said who they are.
 */
export function whose(shown: Shown, name: string | undefined, id: string | undefined): string | undefined {
  return name && signed(shown, name, id, known(shown, name, id));
}

/** What stands after the name of somebody whom the team's owner has not said who they are. */
export const NotConfirmed = () => <> <span className="quiet not-confirmed" title="No owner of the team has said who this is">{NOT_CONFIRMED}</span></>;

/** The same where the line is not one text: `isWhole` with the label, and else as they are called in passing. `theirs`: it was written in another tool, and a word says where. */
export function Who({ shown, name, id, theirs, isWhole = false, isPlain = false, none = "Somebody" }: { shown: Shown; name: string | undefined; id: string | undefined; theirs?: Theirs | undefined; isWhole?: boolean; isPlain?: boolean; none?: string }) {
  const Is = isPlain ? "span" : "b";
  if (theirs) return <><Is className="who-says">{nameThere(name, theirs) || none}</Is> <span className="quiet">on {toolName(theirs.tool)}</span></>;
  const said = <Is className="who-says">{(isWhole ? known(shown, name, id) : called(shown, name)) ?? none}</Is>;
  return isUnsure(shown, name, id) ? <>{said}<NotConfirmed /></> : said;
}

/** What the server did by itself, which has no face. */
export const ByBrigade = ({ did }: { did: string }): ReactNode => <><b className="who-says">Brigade</b> {did}</>;

/** The face of whoever wrote something: one whom the owner has not said who they are has no colour of their own. */
export function Writer({ shown, name, id, theirs }: { shown: Shown; name: string | undefined; id: string | undefined; theirs?: Theirs | undefined }): ReactNode {
  if (!theirs) return <Face name={name} id={id} isUnsure={isUnsure(shown, name, id)} />;
  const person = personThere(shown.people, theirs);
  return <Face name={nameThere(name, theirs)} id={person} isUnsure={person === undefined} />;
}

/** `id`: whose it is, by which the colour is the same whatever they are called. */
export function Face({ name, id, isUnsure = false }: { name: string | undefined; id?: string | undefined; isUnsure?: boolean }) {
  const people = useContext(PeopleContext);
  if (!name) return <span className="face nobody" aria-hidden="true" />;
  // What is in brackets behind a name is a label, and no name.
  const itself = name.replace(/@.*/, "").replace(/\s*\(.*/, "") || name;
  const letters = itself.split(/[\s._-]+/).filter(Boolean);
  const said = letters.length > 1 ? `${letters[0]![0]}${letters.at(-1)![0]}` : itself.slice(0, 2);
  return <span className={isUnsure ? "face unsure-of" : "face"} aria-hidden="true" style={{ "--hue": faceHue(people, name, id) } as React.CSSProperties}>{said.toUpperCase()}</span>;
}

/** The colours that tags have in another tool that the team follows, or whose board is looked at. Any other tag has the colour of its words. */
export const ColoursContext = createContext<Readonly<Record<string, string>>>({});

export function Dot({ tag }: { tag: string }) {
  // A tag can have any name, also one that every object has.
  const colours = useContext(ColoursContext);
  const colour = Object.hasOwn(colours, tag) ? colours[tag] : undefined;
  const its = colour === undefined ? hue(tag) : hueOf(colour);
  return <span className={its === undefined ? "dot grey" : "dot"} aria-hidden="true" style={{ "--hue": its } as React.CSSProperties} />;
}

export function Tag({ tag }: { tag: string }) {
  return <span className="tag"><Dot tag={tag} />{tag}</span>;
}

/** On work that stands on the lists here and whose card is marked as complete in another tool. */
export const CompleteOn = ({ item }: { item: Pick<Item, "stands" | "complete_on"> }): ReactNode =>
  item.stands === "lists" && item.complete_on ? <span className="talk complete-on"><Icon is="check" />Complete on {toolName(item.complete_on)}</span> : null;

/** The sign "!" and the word carry it, and the colour only helps. */
export const Urgent = () => <span className="urgent"><b aria-hidden="true">!</b>Urgent</span>;

/** The title of an item in a line that has no tags, and after it the sign. The words are cut before the sign is, so they are an element of their own. */
export function Title({ item, children }: { item: Item; children: ReactNode }) {
  if (!isUrgent(item)) return <span className="title">{children}</span>;
  return <span className="title signed"><span className="words">{children}</span> <Urgent /></span>;
}

export const listName = ({ lists, past_lists }: Pick<Shown, "lists" | "past_lists">, key: string): string =>
  [...lists, ...past_lists].find((list: List) => list.key === key)?.name ?? key;

/** Where an open item stands in a word: its list, or for a roadmap item its part of the roadmap. One that a list from before has as over is in none. */
export const whereWord = (shown: Shown, item: Item): string => (item.kind ? (item.stands === "done" ? "Done" : PART_NAMES[partOf(shown, item.id) ?? "next"]) : listName(shown, item.list));

/** The sign before an item: the flag of a roadmap item, which nothing else has, that of its word when it is no work now, or how far along its list is. */
export function ItemMark({ shown, item }: { shown: Pick<Shown, "lists" | "finished_list">; item: Pick<Item, "kind" | "list" | "state" | "stands"> }) {
  if (item.kind) return <Icon is="goal" />;
  return standWord(item) ? <OverMark stands={item.stands} /> : <ListMark shown={shown} list={item.list} />;
}

/** A number, or that there is none yet. */
export const numbered = ({ number }: Pick<Item, "number">): string => (number > 0 ? String(number) : "new");

/** What is said of an item that is no work now: that it is put off, or how it ended. */
export function standWord({ state, stands }: Pick<Item, "state" | "stands">): string | undefined {
  if (hasEnded({ state })) return { done: "Done", dropped: "Dropped", later: "Put off", lists: "Ended", ended: "Ended, not said how" }[stands];
  return stands === "later" ? "Put off" : undefined;
}

/** How an item stands, and by what when nobody said it of the item itself. */
export function standing(shown: Shown, item: Item): string {
  if (hasEnded(item) || item.state === "later") return standWord(item)!;
  const list = listName(shown, item.list);
  if (item.shipped) {
    const out = (item.releases ?? []).flatMap((id) => releaseOf(shown, id) ?? []).filter(({ published, dropped }) => published && !dropped);
    return `Done, and out${out.length > 0 ? ` with ${listed(out.map(releaseName))}` : ""}`;
  }
  if (item.stands === "done") return `Done, since ${list} is for finished work`;
  if (item.stands !== "later") return !item.kind ? "On the lists" : { settle: "To settle", now: "On the roadmap, under Now", next: "On the roadmap, under Next", later: "" }[partOf(shown, item.id) ?? "next"];
  if (shown.lists.some(({ key, hidden }) => hidden && key === item.list)) return `Put off, since ${list} is hidden`;
  const over = above(shown, item);
  return over ? `Put off with ${numbered(over)} ${over.title}` : "Put off";
}

/** What takes an item up that nobody put off itself. */
export const takenUpBy = (shown: Shown, item: Item): string => {
  const goal = above(shown, item);
  return item.stands === "later" && goal?.stands === "later" && !shown.lists.some(({ key, hidden }) => hidden && key === item.list)
    ? `Take ${numbered(goal)} up again, or move this to a list for work under way.` : "Move it to another list.";
};

/** One thing that an item waits on, as a line of its own. */
export function waitName(shown: Shown, wait: Wait): string {
  if ("release" in wait) return releaseWords(shown, wait.release);
  if ("member" in wait) return `${called(shown, nameOf(wait, shown))}${isAsked(wait) ? ` to answer a question${wait.apart ? ", which has two answers that are not alike" : ""}` : wait.for ? ` for: ${wait.for}` : ""}`;
  const on = shown.byId.get(wait.item);
  return on ? `${numbered(on)} ${on.title}` : "Something the board does not have";
}

/** The first that an item waits on, and how many more: what a card has room for. */
export function waitShort(shown: Shown, item: Item): { waitsOn?: string | undefined; waitsMore?: number | undefined } {
  const [first, ...more] = waitsOf(shown, item);
  if (!first) return {};
  const on = "item" in first ? shown.byId.get(first.item) : "release" in first ? releaseOf(shown, first.release) : undefined;
  const words = "member" in first ? called(shown, nameOf(first, shown)) : !on ? "something" : "number" in on ? numbered(on) : releaseName(on);
  return { waitsOn: words, waitsMore: more.length };
}

/** All that an item waits on, and from a person what for. */
export function waitWords(shown: Shown, item: Item): string | undefined {
  const all = waitsOf(shown, item).map((wait) => {
    if ("release" in wait) return `${waitName(shown, wait)}${isLost(shown, wait) ? ", which was dropped" : ""}`;
    if ("member" in wait) return waitName(shown, wait);
    const on = shown.byId.get(wait.item);
    return on ? `${numbered(on)}${isLost(shown, wait) ? `, which ${on.stands === "dropped" ? "was dropped" : "ended"}` : ""}` : "something the board does not have";
  });
  return all.length > 0 ? all.join("; ") : undefined;
}

/** The beginning of a text in one line, without its marks. */
export function inShort(text: string): string {
  const all = text.slice(0, 600).replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/^\s*(#+|[-*]|>|\d+\.)\s+/gm, "").replace(/[*`]+/g, "").replace(/\s+/g, " ").trim();
  return all.length > 160 || text.length > 600 ? `${all.slice(0, 160).trimEnd()}…` : all;
}
