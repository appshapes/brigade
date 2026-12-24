// Each team's board, for as long as the page is open, and what they have to tell. A board goes on sending what was done on
// it when somebody looks at another team's, so what it hears then is kept here and not in a part of the page.

import { useSyncExternalStore } from "react";
import type { ActOn } from "../core/acts.ts";
import { Store, type Notice } from "../core/store.ts";
import { isWriting, keep, onDraft } from "./drafts.ts";

export interface Refused {
  key: number;
  store: Store;
  notice: Notice;
  /** Where what was written is now. */
  kept?: string | undefined;
  /** What was written, when it could go back nowhere: it is shown with the refusal. */
  written: string[];
}

export interface Telling {
  done: { store: Store; notice: Notice } | undefined;
  refused: Refused[];
  /** Edits that somebody else's came before. One is shown after the other, because each holds what somebody wrote. */
  conflicts: { key: number; store: Store; edit: ActOn<"edit"> }[];
  /** How many acts have not been answered, in every team. */
  unsent: number;
  /** Something that would be lost with the page. */
  holds: boolean;
}

const stores = new Map<string, Store>();
const listeners = new Set<() => void>();
let telling: Telling = { done: undefined, refused: [], conflicts: [], unsent: 0, holds: false };
let count = 0;

function tell(change: Partial<Telling>): void {
  const next = { ...telling, ...change };
  next.unsent = [...stores.values()].reduce((sum, { shown }) => sum + (shown?.unsent ?? 0), 0);
  next.holds = next.unsent > 0 || next.conflicts.length > 0 || isWriting() || next.refused.some(({ written }) => written.length > 0);
  if (Object.keys(change).length === 0 && next.unsent === telling.unsent && next.holds === telling.holds) return;
  telling = next;
  for (const listener of listeners) listener();
}
onDraft(() => tell({}));

export function storeOf(team_ref: string): Store {
  let store = stores.get(team_ref);
  if (!store) {
    store = new Store(team_ref);
    stores.set(team_ref, store);
    const own = store;
    store.onNotice((notice) => heard(own, notice));
    store.subscribe(() => tell({}));
  }
  return store;
}

function heard(store: Store, notice: Notice): void {
  if (notice.kind === "done") return tell({ done: { store, notice } });
  const key = count++;
  if (notice.conflict) tell({ done: undefined, conflicts: [...telling.conflicts, { key, store, edit: notice.conflict }] });
  else tell({ done: undefined, refused: [...telling.refused, { key, store, notice, ...keepText(store, notice) }] });
}

/** What somebody wrote is not lost with the act that was refused: it goes back to where it was written, or is shown. */
function keepText({ team_ref, shown }: Store, { act, code }: Notice): Pick<Refused, "kept" | "written"> {
  const texts: { key: string; text: string; of: string }[] = [];
  const text = (key: string, text: string | undefined, of = "") => text && texts.push({ key: `${team_ref} ${key}`, text, of });
  let kept = "";
  if (act?.do === "comment") {
    text(`${act.id} comment`, act.text);
    kept = "Your comment is back in its box.";
  } else if (act?.do === "edit") {
    text(`${act.id} title`, act.title?.is, act.title?.was);
    text(`${act.id} description`, act.description?.is, act.description?.was);
    kept = "Your text is there when you edit it again.";
  } else if (act?.do === "add") {
    text("new title", act.title);
    text("new description", act.description);
    kept = "Its text is there when you add one again.";
  }
  if (texts.length === 0) return { written: [] };
  // Nobody who is signed out comes to a box, and a work item that was not added has none.
  const isThere = code !== "unauthenticated" && (!act || !("id" in act) || !!shown?.byId.has(act.id));
  return isThere && keep(texts) ? { kept, written: [] } : { written: texts.map(({ text }) => text) };
}

export const read = {
  done: (): void => tell({ done: undefined }),
  refused: (key: number): void => tell({ refused: telling.refused.filter((one) => one.key !== key) }),
  conflict: (key: number): void => tell({ conflicts: telling.conflicts.filter((one) => one.key !== key) }),
};

export function useTelling(): Telling {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => telling,
  );
}

addEventListener("beforeunload", (event) => {
  if (telling.holds) event.preventDefault();
});
