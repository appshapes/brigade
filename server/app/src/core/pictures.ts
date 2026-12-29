// The teams' own pictures (work item 749). They come with `me`, the answer that has the teams' names, so that nobody sees Brigade's mark first where
// a picture is about to stand. One that this page has already is not sent again, and nothing of them is kept in the browser.

import type { MeAnswer, MeAsk } from "../shapes.ts";
import { ask } from "./ask.ts";

/** The pictures of now that this page was sent, by their hashes. */
const all = new Map<string, string>();
/** Which one each team has. */
const its = new Map<string, string>();
/** Those that this browser cannot draw. */
const undrawn = new Set<string>();
const listeners = new Set<() => void>();
const tells = (): void => {
  for (const listener of listeners) listener();
};
/** How often one was set or taken away here: an answer that was asked for before that says what was so before. */
let moves = 0;
export const pictureMoves = (): number => moves;

export const onPictures = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** A team's picture, as the address that an `img` takes: empty while it is on its way, and nothing when the team has none that can be drawn. */
export const pictureOf = (team_ref: string): string | undefined => {
  const hash = its.get(team_ref);
  return hash === undefined || undrawn.has(hash) ? undefined : (all.get(hash) ?? "");
};

/** Asks who is signed in, with the pictures that this page does not have: this team's alone, or every team's. Those that it has are put into the answer. */
export async function askMe(team_ref?: string, signal?: AbortSignal): Promise<MeAnswer> {
  const had = new Map(all);
  const asks: MeAsk = { pictures: [...had.keys()], ...(team_ref !== undefined && { team_ref }) };
  const answer = await ask("me", asks, signal);
  for (const { picture } of answer.teams) {
    const url = picture && had.get(picture.hash);
    if (url) picture.url = url;
  }
  return answer;
}

/** Takes from an answer which picture each team has, and lets go of every other. */
export function readPictures(teams: Pick<MeAnswer["teams"][number], "team_ref" | "picture">[]): void {
  its.clear();
  all.clear();
  for (const { team_ref, picture } of teams) {
    if (!picture) continue;
    its.set(team_ref, picture.hash);
    if (picture.url) all.set(picture.hash, picture.url);
  }
  tells();
}

/** Whether a team has one that this page was not sent yet. */
export const isAnyMissing = (): boolean => [...its.values()].some((hash) => !all.has(hash));
/** Those did not come, and Brigade's mark stands for them until they are asked for again. */
export function goWithout(): void {
  for (const [team_ref, hash] of its) if (!all.has(hash)) its.delete(team_ref);
  tells();
}
/** The browser cannot draw this one. */
export function isUndrawn(url: string): void {
  for (const [hash, its] of all) if (its === url) undrawn.add(hash);
  tells();
}

/** The owner sets the team's picture, given as a `data:` address, or takes it away. */
export async function setPicture(team_ref: string, url: string | undefined): Promise<void> {
  const { picture } = await ask("picture", url === undefined ? { team_ref, gone: true } : { team_ref, picture: url.slice(url.indexOf(",") + 1) });
  moves++;
  if (picture) all.set(picture.hash, url!);
  if (picture) its.set(team_ref, picture.hash);
  else its.delete(team_ref);
  tells();
}
