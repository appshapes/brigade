// The timeline (work item 752): what was written on work items on a day of the reader's own, or on one work item from its beginning, as
// marks in rows. It draws entries and nothing between them: no time that somebody worked, no sum for a person, and no way to ask for one person alone.

import type { Event, ItemId, Written } from "../shapes.ts";
import { daysAgo, isDay, startOf } from "./changed.ts";

/** What of a history a comment or a decision that is there says itself. */
export const THERE: ReadonlySet<string> = new Set([
  "commented", "asked for a decision", "answered a question", "withdrew a question", "ended a question that nobody answered", "ended a question that is needed no longer", "took back a decision", "wrote down a decision",
]);

/** What the address of the timeline has: the day when it is not today, the list instead of the drawing, and the one work item whose whole time is shown. */
export interface TimelineView {
  day?: string;
  as?: "list";
  of?: ItemId;
}
export const timelineView = ({ day, as, of }: Record<string, unknown>): TimelineView => ({
  ...(isDay(day) && day !== daysAgo(0) && { day }),
  ...(as === "list" && { as }),
  ...(typeof of === "string" && of && { of }),
});

const MINUTE = 60_000;
export interface Day {
  /** When it begins and ends for the reader, whose clocks can have been put on or back on it. */
  from: Date;
  until: Date;
}
export function dayFrom(day: string): Day {
  const from = startOf(day);
  return { from, until: new Date(from.getFullYear(), from.getMonth(), from.getDate() + 1) };
}
/** So many days from it, on the reader's calendar. */
export function dayBeside(day: string, by: number): string {
  const at = startOf(day);
  return daysAgo(-by, at);
}

/** The hours that stand over the drawing, and how far along the day each is, from 0 to 1. The last is the end of the day. */
export function hoursOf({ from, until }: Day): { hour: number; at: number }[] {
  const along = (at: Date) => (at.getTime() - from.getTime()) / (until.getTime() - from.getTime());
  return [0, 3, 6, 9, 12, 15, 18, 21, 24].map((hour) => ({ hour: hour % 24, at: along(new Date(from.getFullYear(), from.getMonth(), from.getDate(), hour)) }));
}

/** How many minutes one mark stands for in a drawing this wide, so that two beside each other are told apart. */
const STEPS = [30, 60, 120, 180] as const;
const APART = 18;
export const stepIn = (width: number): number => STEPS.find((minutes) => (width / 1440) * minutes >= APART) ?? 180;

/** One mark, how far along it stands, and what it is of, the oldest first. */
export interface Mark {
  at: number;
  entries: Written[];
}
export function marksOf(entries: Written[], { from, until }: Day, step: number): Mark[] {
  const whole = until.getTime() - from.getTime();
  const bins = new Map<number, Written[]>();
  for (const one of entries) {
    const bin = Math.floor((Date.parse(one.at) - from.getTime()) / (step * MINUTE));
    bins.set(bin, [...(bins.get(bin) ?? []), one]);
  }
  // The last of a day that is no whole number of them long is shorter, and its mark stands in the middle of it all the same.
  return [...bins].map(([bin, entries]) => ({ at: (bin * step * MINUTE + Math.min((bin + 1) * step * MINUTE, whole)) / 2 / whole, entries }));
}

export interface Row {
  key: string;
  entries: Written[];
}
function rowsBy(entries: readonly Written[], keyOf: (one: Written) => string): Row[] {
  const rows = new Map<string, Written[]>();
  for (const one of entries) {
    const key = keyOf(one);
    const row = rows.get(key);
    if (row) row.push(one);
    else rows.set(key, [one]);
  }
  return [...rows].map(([key, entries]) => ({ key, entries }));
}
const time = (one: Written | undefined): number => Date.parse(one!.at);
/** One row for each work item, the one that was written on last first. */
export const rowsOfDay = (entries: readonly Written[]): Row[] =>
  rowsBy(entries, ({ item }) => item).sort((a, b) => time(b.entries.at(-1)) - time(a.entries.at(-1)));
/** One row for each member under each name of a session, and for each in the app, in the order in which they came to the work item. */
export const rowsOfOne = (entries: readonly Written[]): Row[] => rowsBy(entries, ({ by_id, by, session }) => JSON.stringify([by_id ?? by, session]));

/** Whether an entry brought something that stands among the comments. */
export const isComment = ({ what }: Pick<Event, "what">): boolean => what.split("; ").some((words) => THERE.has(words));

/** An entry as it is looked for on its work item: by its time and whoever wrote it. */
export type EntrySought = Pick<Written, "item" | "at" | "by" | "by_id">;
export const isOfEntry = (one: Pick<Event, "at" | "by" | "by_id">, { at, by, by_id }: Omit<EntrySought, "item">): boolean =>
  one.at === at && (by_id === undefined ? one.by === by : one.by_id === by_id);
