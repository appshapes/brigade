// What a person is called where they are named in passing.

import type { Person } from "../shapes.ts";
import { short } from "./named.ts";

interface Names {
  /** How many go by each short name. */
  times: Map<string, number>;
  /** What somebody is shown by who was given their name: nobody else's address is cut down to it. */
  given: Set<string>;
}

const names = new WeakMap<Person[], Names>();
const plain = (name: string): string => name.trim().toLowerCase();

/** Whoever has no name but an address goes by what is before the at sign, unless that is somebody else's too. */
export function called<Name extends string | undefined>({ people }: { people: Person[] }, name: Name): Name {
  if (name === undefined) return name;
  let known = names.get(people);
  if (!known) {
    names.set(people, (known = { times: new Map(), given: new Set() }));
    for (const one of new Set(people.map(({ name }) => name))) known.times.set(short(one), (known.times.get(short(one)) ?? 0) + 1);
    for (const { name, named } of people) if (named) known.given.add(plain(name)).add(plain(`${name} (${named.label})`));
  }
  const cut = short(name);
  const isWhole = (known.times.get(cut) ?? 0) > 1 || known.given.has(plain(cut)) || known.given.has(plain(name));
  return (isWhole ? name : cut) as Name;
}
