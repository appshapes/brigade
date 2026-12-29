// The teams' own pictures (work item 749). They come with `me`, the answer that has the teams' names, so that nobody sees Brigade's mark first where
// a picture is about to stand. One that this page has already is not sent again, and nothing of them is kept in the browser.

import type { MeAnswer, MeAsk } from "../shapes.ts";
import { ask } from "./ask.ts";

/** Every picture this page was sent, by its hash. */
const all = new Map<string, string>();
/** Which one each team has. */
const its = new Map<string, string>();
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

/** A team's picture, as the address that an `img` takes: empty while it is on its way, and nothing when the team has none. */
export const pictureOf = (team_ref: string): string | undefined => {
  const hash = its.get(team_ref);
  return hash === undefined ? undefined : (all.get(hash) ?? "");
};

/** Asks who is signed in, with the pictures that this page does not have: this team's alone, or every team's. */
export async function askMe(team_ref?: string, signal?: AbortSignal): Promise<MeAnswer> {
  const asks: MeAsk = { pictures: [...all.keys()], ...(team_ref !== undefined && { team_ref }) };
  const answer = await ask("me", asks, signal);
  for (const { picture } of answer.teams) if (picture?.url) all.set(picture.hash, picture.url);
  return answer;
}

type Of = Pick<MeAnswer["teams"][number], "team_ref" | "picture">;
/** Whether a team has one that this page was not sent yet. */
export const isAnyMissing = (teams: Of[]): boolean => teams.some(({ picture }) => picture && !all.has(picture.hash));

/** Takes from an answer which picture each team has. */
export function readPictures(teams: Of[]): void {
  its.clear();
  for (const { team_ref, picture } of teams) if (picture) its.set(team_ref, picture.hash);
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
