// What sessions say of the work in progress: which sentences an open work item shows, in which order, and whose each is.

import type { Person, Saying } from "../shapes.ts";
import { called } from "./called.ts";
import { personNow } from "./view.ts";

/**
 * Those that name the work item. First the one that begins with its number, then the latest; one that names many work items
 * says little of this one, and is last.
 */
export function sayingsOn(all: readonly Saying[], id: string): Saying[] {
  const rank = (one: Saying): number => (one.many ? 2 : one.first && one.on[0] === id ? 0 : 1);
  return all.filter(({ on }) => on.includes(id)).sort((a, b) => rank(a) - rank(b) || Date.parse(b.at ?? "") - Date.parse(a.at ?? "") || (a.at ? -1 : b.at ? 1 : 0));
}

/** Whose session it is. For somebody who was given a name the label they go by stands behind it: a name can be anything. */
export function sessionOf(shown: { people: Person[]; you: string }, { by, by_id }: Saying): string {
  const id = by_id && personNow(shown, by_id);
  if (id && id === shown.you) return "Your session";
  const person = shown.people.find((one) => one.id === id);
  const label = person?.named?.label;
  const isGiven = !!label && label.toLowerCase() !== person!.name.toLowerCase();
  return `${isGiven ? person!.name : called(shown, person?.name || by) || "Somebody"}’s session${isGiven ? ` (${label})` : ""}`;
}

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

const counted = (count: number, what: string): string => `${count} ${what}${count === 1 ? "" : "s"} ago`;

/** How long ago, in words. The clock of the machine can be behind the server's. */
export function agoOf(at: string, now: number): string {
  const minutes = Math.floor((now - Date.parse(at)) / MINUTE);
  if (minutes < 1) return "just now";
  if (minutes < 60) return counted(minutes, "minute");
  if (minutes < 24 * 60) return counted(Math.floor(minutes / 60), "hour");
  return counted(Math.floor(minutes / (24 * 60)), "day");
}

/** The day as somebody says it, on the reader's own calendar: today, yesterday, or none of the two. */
export function nearDay(at: string, now: number): "today" | "yesterday" | undefined {
  const day = (time: number) => new Date(time).setHours(0, 0, 0, 0);
  const days = Math.round((day(now) - day(Date.parse(at))) / DAY);
  return days <= 0 ? "today" : days === 1 ? "yesterday" : undefined;
}
