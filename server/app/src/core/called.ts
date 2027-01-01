// What a person is called where they are named in passing.

import type { Person, Theirs } from "../shapes.ts";
import { nameThere, toolName } from "./elsewhere.ts";
import { short } from "./named.ts";

/** What is said of somebody whom a line names, while the team's owner has not said who they are. */
export const NOT_CONFIRMED = "(name not confirmed)";

/**
 * Whether that is so: the board has people, and whoever wrote this, decided it or was asked is none of them, or one who waits. The label they typed
 * is shown, and it can read as a colleague's. Of what was written in another tool the board says where, which is all that is known of it.
 */
export function isUnsure({ people }: { people: Person[] }, name: string | undefined, id: string | undefined, theirs?: Theirs): boolean {
  const is = !!name && !theirs && people.length > 0 && (id === undefined || !people.some((one) => !one.waits && (one.id === id || one.former_ids?.includes(id))));
  wasSaid ||= is;
  return is;
}

let wasSaid = false;
/** Whether this tab has said it of anybody of the team it shows: the page People explains it to whoever may have seen it, and to nobody else. */
export const wasUnsure = (): boolean => wasSaid;
/** Another team is shown from here on. */
export const isSureAgain = (): void => void (wasSaid = false);

/** A name as it is said, with that behind it. */
export const signed = (shown: { people: Person[] }, name: string, id: string | undefined, said = name, theirs?: Theirs): string =>
  theirs ? called(shown, name, theirs) : isUnsure(shown, name, id) ? `${said} ${NOT_CONFIRMED}` : said;

interface Names {
  /** How many go by each short name, letter case aside: one who was given a name goes by their label as well. */
  times: Map<string, number>;
  /** What somebody is shown by who was given their name: nobody else's address is cut down to it. And each address of which somebody else goes or went by the short form. */
  whole: Set<string>;
}

const names = new WeakMap<Person[], Names>();
const plain = (name: string): string => name.trim().toLowerCase();

/** Whoever has no name but an address goes by what is before the at sign, unless that is somebody else's too. `theirs`: it was written in another tool. */
export function called<Name extends string | undefined>({ people }: { people: Person[] }, name: Name, theirs?: Theirs): Name | string {
  if (name === undefined) return name;
  if (theirs) return `${nameThere(name, theirs, people)} on ${toolName(theirs.tool)}`;
  let known = names.get(people);
  if (!known) {
    names.set(people, (known = { times: new Map(), whole: new Set() }));
    const all = new Set(people.flatMap(({ name, named }) => [plain(name), ...(named?.label ? [plain(named.label)] : [])]));
    for (const one of all) known.times.set(short(one), (known.times.get(short(one)) ?? 0) + 1);
    for (const { name, named } of people) if (named) known.whole.add(plain(name)).add(plain(`${name} (${named.label})`));
    for (const { name, named, whole } of people) if (whole) for (const one of [name, named?.label ?? ""]) if (one.includes("@")) known.whole.add(plain(one));
  }
  const cut = short(name);
  const isWhole = (known.times.get(plain(cut)) ?? 0) > 1 || known.whole.has(plain(cut)) || known.whole.has(plain(name));
  return (isWhole ? name : cut) as Name;
}
