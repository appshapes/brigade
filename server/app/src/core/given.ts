// What somebody else gave the person: a work item that is theirs now or that waits on them, or a question that asks them (work item
// 640). Home marks it as new until they open it. This browser keeps what they opened, and the board has nothing of it.

import type { Given, Item } from "../shapes.ts";
import { ofProject, ofRequirement } from "./named.ts";
import { isNoteSeen, type Seen } from "./own.ts";
import type { Shown } from "./store.ts";

/** Whether it is new to them. What was there before `since` is not: this browser cannot tell what of that they have seen. */
export const isNewTo = (you: string, seen: Seen | undefined, since: string, { version, at, by_id }: Pick<Given, "version" | "at" | "by_id">): boolean => by_id !== you && at > since && !isNoteSeen(seen, version);

const givenTo = (item: Item, you: string): readonly Given[] => item.given?.[you] ?? [];
/** The change that made it theirs. */
export const givenAsTheirs = (item: Item, you: string): Given | undefined => givenTo(item, you).find(({ waits }) => !waits);
/** The change that made it wait on them for that. */
export const givenAsWait = (item: Item, you: string, words: string): Given | undefined => givenTo(item, you).find((one) => one.waits && (one.for ?? "") === words);

/** What the page calls the thing that a question is of: nothing for a requirement whose project was not read yet. */
export function placeOn(shown: Shown, place: string): string | undefined {
  const [kind, id = ""] = place.split("/");
  if (kind === "items") return id;
  if (kind === "projects") return ofProject(id);
  const project = [...shown.pages.values()].find(({ requirements }) => requirements.some((one) => one.id === id));
  return project && ofRequirement(project.id, id);
}

/** By what this browser keeps that a question was seen: the work item it is on, or its place. */
export const keptBy = (place: string): string => (place.startsWith("items/") ? place.slice("items/".length) : place);

/** What of a work item is seen once it is open, beside its comments: what they were given with it, and the questions on it. */
export const newWith = (shown: Shown, id: string): string[] => {
  const item = shown.byId.get(id);
  const asked = (shown.asked ?? []).filter((one) => one.in === `items/${id}`);
  const answered = (shown.replies ?? []).filter((one) => one.in === `items/${id}`);
  return [...(item ? givenTo(item, shown.you) : []), ...asked, ...answered].map(({ version }) => version);
};
