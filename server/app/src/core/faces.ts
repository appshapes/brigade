// The colours of the faces: ten, 36 degrees apart, and in a team of up to ten people no two have the same.

import type { Person, PersonId } from "../shapes.ts";

const COLOURS = 10;
/** It goes through all of the ten, and the next one is no neighbour. */
const STEP = 3;

/** A number that is always the same for one text. */
export function hashed(text: string): number {
  let hash = 7;
  for (const character of text) hash = (Math.imul(hash, 31) + character.codePointAt(0)!) >>> 0;
  return hash;
}

type Places = ReadonlyMap<PersonId, number>;
const known = new WeakMap<readonly Person[], Places>();

/**
 * Each person's place among the colours. They take them in the order in which they came to the board, so somebody who joins changes
 * nobody else's: the one their id picks, or the next of those that the fewest have.
 */
export function placesOf(people: readonly Person[]): Places {
  let places = known.get(people);
  if (places) return places;
  const taken = Array<number>(COLOURS).fill(0);
  const came = ({ came }: Person) => (came ? Date.parse(came) : 0);
  places = new Map(
    [...people].sort((a, b) => came(a) - came(b) || (a.id < b.id ? -1 : 1)).flatMap(({ id, former_ids = [] }) => {
      const fewest = Math.min(...taken);
      let place = hashed(id) % COLOURS;
      while (taken[place]! > fewest) place = (place + STEP) % COLOURS;
      taken[place]! += 1;
      return [id, ...former_ids].map((one) => [one, place] as const);
    }),
  );
  known.set(people, places);
  return places;
}

/** The hue of a face. What is no person of the board has one by its text, which can be a person's too. */
export const faceHue = (people: readonly Person[], text: string, id?: PersonId): number =>
  15 + (360 / COLOURS) * ((id === undefined ? undefined : placesOf(people).get(id)) ?? hashed(id ?? text) % COLOURS);
