// What the app says once to somebody new: the welcome to a team, and the three things that make the app quick. Put away it stays
// away, in each of the person's browsers: the server keeps it, for the person alone (ADR 0078). When one is due is counted in this
// browser, where it is lost without harm.

import type { Once, PutAwayAnswer, PutAwayAsk } from "../shapes.ts";
import { ask } from "./ask.ts";
import { onOwn, own, ownIs, shortOf } from "./own.ts";

/** What is said of the app and not of a team: put away in one team, it is away in all. */
export type Quick = Exclude<Once, "welcome">;

/** How often somebody does it the long way before they are told of the short one. */
const OFTEN = 3;

export class PutAway {
  private teams = new Map<string, Set<Once>>();
  /** What the server has not taken yet: said to it again whenever it is asked who is here. */
  private waiting = new Map<string, PutAwayAsk>();
  private listeners = new Set<() => void>();
  private readonly send: (asks: PutAwayAsk) => Promise<PutAwayAnswer>;

  constructor(send: (asks: PutAwayAsk) => Promise<PutAwayAnswer> = (asks) => ask("put-away", asks, undefined, true)) {
    this.send = send;
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** What the server has. It only ever grows, so an answer that is old takes nothing back. */
  read(teams: { team_ref: string; put_away?: Once[] }[]): void {
    // A server from before this says nothing of it.
    for (const { team_ref, put_away = [] } of teams) this.add(team_ref, put_away);
    for (const asks of this.waiting.values()) void this.go(asks);
  }

  has(team_ref: string, what: Once): boolean {
    if (what === "welcome") return !!this.teams.get(team_ref)?.has(what);
    return [...this.teams.values()].some((all) => all.has(what));
  }

  put(team_ref: string, what: Once): void {
    if (this.has(team_ref, what)) return;
    this.add(team_ref, [what]);
    const asks = { team_ref, what };
    this.waiting.set(`${team_ref} ${what}`, asks);
    void this.go(asks);
  }

  private add(team_ref: string, more: readonly Once[]): void {
    const all = this.teams.get(team_ref) ?? new Set();
    const before = all.size;
    for (const what of more) all.add(what);
    this.teams.set(team_ref, all);
    if (all.size > before) for (const listener of this.listeners) listener();
  }

  private async go(asks: PutAwayAsk): Promise<void> {
    try {
      const { put_away } = await this.send(asks);
      this.waiting.delete(`${asks.team_ref} ${asks.what}`);
      this.add(asks.team_ref, put_away);
    } catch {
      // It is away on this page, and is said to the server again later. Nobody has to hear of that.
    }
  }
}

export const away = new PutAway();

/**
 * What somebody did the long way, in this browser: how often each was done, and which quick way was said of it, on which day.
 * One a day, so that nobody new is told of three, and each on one day only, whether it was put away or not.
 */
interface Done {
  times: Readonly<Record<string, number>>;
  said: Readonly<Partial<Record<Quick, { what: string; day: string }>>>;
}
/** Filters come and go: of more than these the oldest are forgotten, and are counted anew. */
const KEPT = 40;
const keyOf = (account: string): string => `brigade-once ${account}`;
/** A filter has the words that somebody typed, and this browser keeps none of them. */
const keyFor = (what: Quick, of: string): string => (of ? `${what} ${shortOf(of)}` : what);
const dayOf = (date: Date): string => date.toLocaleDateString("sv");
const isRecord = (value: unknown): value is object => typeof value === "object" && value !== null && !Array.isArray(value);

function doneBy(account: string): Done {
  const kept = own(keyOf(account)) as Partial<Done> | undefined;
  return { times: isRecord(kept?.times) ? kept.times : {}, said: isRecord(kept?.said) ? kept.said : {} };
}

/** Counts one time of the long way, of a quick one that can be said here. */
export function count(account: string, what: Quick, of = ""): void {
  const { times, said } = doneBy(account);
  const key = keyFor(what, of);
  const { [key]: before = 0, ...others } = times;
  if (said[what] || before >= OFTEN) return;
  ownIs(keyOf(account), { times: { ...Object.fromEntries(Object.entries(others).slice(1 - KEPT)), [key]: before + 1 }, said });
}

/** Whether a quick way is to be said, of what somebody came to when that is one of several: the third time, unless another was said that day. */
export function isDue(account: string, what: Quick, of = "", now = new Date()): boolean {
  const { times, said } = doneBy(account);
  const key = keyFor(what, of);
  const had = said[what];
  if (had) return had.day === dayOf(now) && had.what === key;
  return (times[key] ?? 0) >= OFTEN && !Object.values(said).some(({ day }) => day === dayOf(now));
}

/** It is on the page: this is its day, and no other's. */
export function isShown(account: string, what: Quick, of = "", now = new Date()): void {
  const { times, said } = doneBy(account);
  if (!said[what]) ownIs(keyOf(account), { times, said: { ...said, [what]: { what: keyFor(what, of), day: dayOf(now) } } });
}

export { onOwn };
