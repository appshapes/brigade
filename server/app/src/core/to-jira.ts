// How work that ends here ends in a space of Jira, and what new work becomes there, once an owner of the team lets what is changed here go there, in
// trial (work items 837 and 838). The server says which statuses and types of work there are; the sentences are made here.

import type { BoardFollowed, EndsThere, TypeThere } from "../shapes.ts";
import { aKind } from "./in-step.ts";
import { count, quoted } from "./look.ts";
import { listed } from "./project.ts";

/** The statuses that work goes to when it ends here, by their ids. Without `dropped` what is dropped here stays as it is there. An empty one is to be chosen again. */
export interface GoesTo {
  done: string;
  dropped: string | undefined;
}

/** What was chosen, or what is proposed before changes go there: the first of each there. None while the server has not read the space yet. */
export function goesTo({ space, writes }: Pick<BoardFollowed, "space" | "writes">): GoesTo | undefined {
  // A server that forgot the one forgot both. Nothing is proposed then: it would look like a choice, and nothing goes there.
  if (writes) return writes.done_to ? { done: writes.done_to, dropped: writes.dropped_to ?? undefined } : { done: "", dropped: "" };
  const first = (is_dropped: boolean) => space?.ends?.find((end) => end.is_dropped === is_dropped)?.id;
  const done = first(false);
  return done === undefined ? undefined : { done, dropped: first(true) };
}

/** The one of them that was chosen: each type can have one of its own under that name. */
export const endOf = (ends: readonly EndsThere[], id: string | undefined): EndsThere | undefined => ends.find((end) => id !== undefined && (end.id === id || end.also?.includes(id)));
/** Whether it is to be chosen again: nobody knows it, or it is not there any more. */
export const isLost = (ends: readonly EndsThere[], id: string | undefined): boolean => id === "" || (id !== undefined && ends.length > 0 && !endOf(ends, id));

/** What an owner has to choose again, and what is so until then. */
export function lostSaid(ends: readonly EndsThere[], { done, dropped }: GoesTo, isYours: boolean): string | undefined {
  const lost = [isLost(ends, done) ? "done" : [], isLost(ends, dropped) ? "dropped" : []].flat();
  // Before the statuses are read there is nothing to choose from.
  if (lost.length === 0 || ends.length === 0) return undefined;
  const isBoth = lost.length === 2;
  return `What is ${lost.join(" or ")} here stays as it is there until ${isYours ? "you choose" : "an owner of the team chooses"} a status for ${isBoth ? "each" : "it"} again${isBoth && isYours ? ", for done work first" : ""}. Then it goes there by itself.`;
}

/** Up to three types by name, and how many others. */
const some = (names: readonly string[]): string => (names.length <= 3 ? listed(names) : `${names.slice(0, 2).join(", ")} and ${count(names.length - 2)} other types`);

/** What a type of work item has no status for, of the ones that are chosen: work of that type cannot end there as the rest does. */
export function lacksSaid(ends: readonly EndsThere[], { done, dropped }: GoesTo): string[] {
  return ([[done, "done"], [dropped, "dropped"]] as const).flatMap(([id, how]) => {
    const { name, lacks = [] } = endOf(ends, id) ?? {};
    const [one] = lacks;
    if (name === undefined || one === undefined) return [];
    return [lacks.length === 1
      ? `${aKind(one).replace(/^a/, "A")} has no ${quoted(name)} in Jira. One that is ${how} here stays as it is there.`
      : `${some(lacks)} have no ${quoted(name)} in Jira. Work of these types that is ${how} here stays as it is there.`];
  });
}

/** Why nothing that is made here can become a work item of a type: what somebody has to fill in on a new one. */
export const needsSaid = ([one, ...others]: TypeThere["wants"]): string | undefined =>
  one === undefined ? undefined : `needs ${others.length > 1 ? `${quoted(one)} and ${count(others.length)} others` : listed([one, ...others].map(quoted))}`;
