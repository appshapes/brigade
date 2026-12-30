// What a person starred in a team, and which comments that are for them they put away (ADR 0087). The server keeps it, for the person alone (ADR 0072), so it is there in each of their
// browsers. A star is an address in the team, from its page on: `board?tag=web`, or `board/0123456789abcdef`. What it is
// called is the board's to say.

import type { Once, OwnerTold, StarAnswer, StarAsk, TeamPicture, Trials } from "../shapes.ts";
import { ask, Failed, inTurn, sentence } from "./ask.ts";
import { away } from "./once.ts";
import { ownerMoves, readOwners } from "./owners.ts";
import { pictureMoves, readPictures } from "./pictures.ts";
import { readFileBytes } from "./files.ts";
import { readTrials, trialMoves } from "./trials.ts";

/** One star at a place, or taken away. */
interface Put {
  star: string;
  place?: number;
}

function placed(stars: string[], { star, place }: Put): string[] {
  const others = stars.filter((other) => other !== star);
  return place === undefined ? others : others.toSpliced(place, 0, star);
}

export class Stars {
  /** As this tab shows them: what the server has, with what is on its way there. */
  shown: string[] = [];
  /** How often it was changed or answered here: a list that was asked for before that is an old one. */
  moves = 0;
  private there: string[] = [];
  private waiting: Put[] = [];
  private sending = false;
  private listeners = new Set<() => void>();
  private readonly send: (star: StarAsk) => Promise<StarAnswer>;
  private readonly team_ref: string;
  /** Hears that the server took a change. */
  private readonly taken: () => void;
  private readonly are: string;

  constructor(team_ref: string, send: (star: StarAsk) => Promise<StarAnswer> = (star) => ask("star", star, undefined, true), taken = () => {}, are = "Your stars are") {
    this.team_ref = team_ref;
    this.send = send;
    this.taken = taken;
    this.are = are;
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** The list as the server has it. */
  read(there: string[]): void {
    this.there = there;
    const shown = this.waiting.reduce(placed, there);
    if (shown.join("\n") === this.shown.join("\n")) return;
    this.shown = shown;
    for (const listener of this.listeners) listener();
  }

  /** Puts one at a place, the first when none is said, or with `undefined` takes it away. `say` hears why it was not done. */
  put(star: string, place: number | undefined, say: (text: string) => void): void {
    this.waiting.push(place === undefined ? { star } : { star, place });
    this.moves++;
    this.read(this.there);
    void this.go(say);
  }

  /**
   * The page is going: what waits for an answer before it goes at once, or it would not go at all. Sent side by side they can come
   * in another order, so of one star that was moved again and again the last place goes alone.
   */
  leave(): void {
    const left = this.waiting.slice(1);
    for (const put of left.filter(({ star }, at) => star !== left[at + 1]?.star)) void this.send(this.asks(put)).catch(() => {});
  }

  private asks({ star, place }: Put): StarAsk {
    return { team_ref: this.team_ref, star, ...(place === undefined ? { gone: true } : { place }) };
  }

  /** One after the other, so that the server has them in the order they were made. */
  private async go(say: (text: string) => void): Promise<void> {
    if (this.sending) return;
    this.sending = true;
    while (this.waiting[0]) {
      const asked = this.asks(this.waiting[0]);
      let there: string[] | undefined;
      try {
        // One whose answer was lost may have been done, and done again it is the same.
        ({ stars: there } = await this.send(asked).catch((error) => {
          if (error instanceof Failed && error.retryable) return this.send(asked);
          throw error;
        }));
      } catch (error) {
        say(`${this.are} as they were. ${sentence(error)}`);
      }
      this.waiting.shift();
      this.moves++;
      // Another browser's may have come while this one was on its way.
      this.read(there ?? this.there);
      if (there) this.taken();
    }
    this.sending = false;
  }
}

const all = new Map<string, Stars>();
// Another window of this browser shows them at once.
let channel: BroadcastChannel | undefined;
const elsewhere = (): BroadcastChannel => (channel ??= new BroadcastChannel("brigade-stars"));

/** Runs whenever something was starred in another tab of this browser. */
export function onOthers(run: () => void): () => void {
  elsewhere().addEventListener("message", run);
  return () => elsewhere().removeEventListener("message", run);
}

export function starsOf(team_ref: string): Stars {
  const stars = all.get(team_ref) ?? new Stars(team_ref, undefined, () => elsewhere().postMessage(""));
  all.set(team_ref, stars);
  return stars;
}

const allAway = new Map<string, Stars>();
/** Which comments that are for them a person put away: kept as stars are, each behind the others. */
export function notesAwayOf(team_ref: string): Stars {
  const send = async ({ star, gone }: StarAsk): Promise<StarAnswer> => {
    const { notes_away } = await ask("note-away", { team_ref, note: star, ...(gone && { back: true }) }, undefined, true);
    return { team_ref, stars: notes_away };
  };
  const away = allAway.get(team_ref) ?? new Stars(team_ref, send, () => elsewhere().postMessage(""), "The comments for you are");
  allAway.set(team_ref, away);
  return away;
}

export function leaveStars(): void {
  for (const stars of [...all.values(), ...allAway.values()]) stars.leave();
}

const next = inTurn();

/**
 * Asks who is signed in, and takes from the answer what the person put away, and each team's picture, stars and notes, what is on there of the features in trial, and whether they own it: not from one that is older than another that was taken, not
 * those that were changed here meanwhile, and none of somebody who is not the one that this page is of.
 */
export async function withStars<Answer extends { teams: { team_ref: string; stars: string[]; put_away: Once[]; notes_away?: string[]; trials?: Trials; picture?: TeamPicture; owner?: boolean; owners_told?: OwnerTold[] }[]; file_bytes?: number }>(
  asking: () => Promise<Answer>, isTheirs: (answer: Answer) => boolean | Promise<boolean> = () => true,
): Promise<Answer> {
  const movesOf = (all: Map<string, Stars>) => new Map([...all].map(([team_ref, { moves }]) => [team_ref, moves]));
  const [before, awayBefore] = [movesOf(all), movesOf(allAway)];
  const [picturesBefore, trialsBefore, ownersBefore] = [pictureMoves(), trialMoves(), ownerMoves()];
  const isNews = next();
  const answer = await asking();
  if (!(await isTheirs(answer)) || !isNews()) return answer;
  away.read(answer.teams);
  if (pictureMoves() === picturesBefore) readPictures(answer.teams);
  if (trialMoves() === trialsBefore) readTrials(answer.teams);
  readFileBytes(answer.file_bytes);
  if (ownerMoves() === ownersBefore) readOwners(answer.teams);
  for (const { team_ref, stars, notes_away = [] } of answer.teams) {
    const away = notesAwayOf(team_ref);
    if (away.moves === (awayBefore.get(team_ref) ?? 0)) away.read(notes_away);
    const here = starsOf(team_ref);
    if (here.moves === (before.get(team_ref) ?? 0)) here.read(stars);
  }
  return answer;
}
