// Each team's board, for as long as the page is open, and what they have to tell. A board goes on sending what was done on
// it when somebody looks at another team's, so what it hears then is kept here and not in a part of the page.

import { requirementOf } from "../core/project.ts";
import { useSyncExternalStore } from "react";
import { TEXTS, type ActOn } from "../core/acts.ts";
import { isOut } from "../core/ask.ts";
import { onProject } from "../core/named.ts";
import { Store, type Notice } from "../core/store.ts";
import type { ToSay } from "../shapes.ts";
import { choose, chosen, conflictKey, forgetDrafts, hasBox, isWriting, keep, keepBoxes, moved, onDraft, takeDrafts, writerNow } from "./drafts.ts";
import { onKept, undone } from "./keeping.ts";

/** What is chosen for a new work item, beside its texts. */
export interface Choice {
  list: string | undefined;
  assignee: string;
  tags: string;
  above: string;
  kind: boolean;
  /** Whether another one is added after it, and the ids of those that were, one after the other. */
  more: boolean;
  added: string[];
}

export interface Refused {
  key: number;
  store?: Store;
  notice: Notice;
  /** Where what was written is now. */
  kept?: string | undefined;
  /** What was written, when it could go back nowhere: it is shown with the refusal. */
  written: string[];
  /** It came while no page was there to tell of it, or none was a moment later: the person was signed out. */
  unseen?: boolean;
}

export interface Telling {
  done: { store: Store; notice: Notice } | undefined;
  /** What this person's acts leave to be said of requirements. */
  toSay: { store: Store; id: string; asks: ToSay }[];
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
let telling: Telling = { done: undefined, toSay: [], refused: [], conflicts: [], unsent: 0, holds: false };
let count = 0;

function tell(change: Partial<Telling>): void {
  const next = { ...telling, ...change };
  next.unsent = [...stores.values()].reduce((sum, { shown }) => sum + (shown?.unsent ?? 0), 0);
  next.holds = next.unsent > 0 || hasBox() || isHeld(next);
  if (Object.keys(change).length === 0 && next.unsent === telling.unsent && next.holds === telling.holds) return;
  telling = next;
  for (const listener of listeners) listener();
}
/** Whether something somebody wrote is nowhere but on this page. */
const isHeld = ({ conflicts, refused }: Telling): boolean =>
  conflicts.length > 0 || isWriting() || refused.some(({ written }) => written.length > 0);
onDraft(() => tell({}));

export function storeOf(team_ref: string): Store {
  let store = stores.get(team_ref);
  if (!store) {
    store = new Store(team_ref);
    stores.set(team_ref, store);
    const own = store;
    store.onNotice((notice) => heard(own, notice));
    store.subscribe(() => tell({}));
    store.onUndone = (act, edit) => undone(own, act, edit);
    store.onNamed = (from, to) => {
      moved(`${team_ref} ${from} `, `${team_ref} ${to} `);
      const { above, added, ...kept } = chosen<Choice>(`${team_ref} new`);
      const now = (id: string) => (id === from ? to : id);
      if (added) choose(`${team_ref} new`, { ...kept, above: now(above ?? ""), added: added.map(now) });
    };
  }
  return store;
}

function heard(store: Store, notice: Notice): void {
  if (notice.kind === "done") return tell({ done: { store, notice } });
  if (notice.kind === "to say") {
    const now = (notice.to_say ?? []).map((one) => ({ store, ...one }));
    const others = telling.toSay.filter((one) => one.store !== store || !now.some(({ id }) => id === one.id));
    return tell({ toSay: [...others, ...now] });
  }
  const key = count++;
  if (notice.conflict) {
    const { conflict } = notice;
    keep(TEXTS.flatMap((field) => {
      const text = conflict[field];
      return text ? [{ key: `${conflictKey(store.team_ref, conflict.id, key)} ${field}`, text: text.is, of: text.was }] : [];
    }));
    tell({ done: undefined, conflicts: [...telling.conflicts, { key, store, edit: conflict }] });
    return;
  }
  const { kept, written } = keepText(store, notice);
  // What was being written on a new work item goes with it when that is refused.
  const on = (notice.act?.do === "add" || notice.act?.do === "add-requirement") ? takeDrafts(`${store.team_ref} ${notice.id} `) : [];
  tell({ done: undefined, refused: [...telling.refused, { key, store, notice, kept, written: [...written, ...on], unseen: !isTelling || isOut(notice.code) }] });
}

onKept.add((store, id, field) => {
  const isOver = ({ store: its, notice: { act }, written }: Refused) => its === store && act?.do === "edit" && store.now(act.id) === id && !!act[field] && written.length === 0;
  if (telling.refused.some(isOver)) tell({ refused: telling.refused.filter((one) => !isOver(one)) });
});

/** Shows texts that were written before the page was loaded anew, and have no box in this one. */
export function tellLeft(written: string[]): void {
  if (written.length === 0) return;
  const text = "This page was loaded anew, and something you had written has no place on it any more.";
  tell({ refused: [...telling.refused, { key: count++, notice: { kind: "not undone", text }, written }] });
}

/** Lets go of everything this person did and wrote and has not sent, here and in every other tab. */
export function leaveNothing(): void {
  elsewhere.postMessage(writerNow());
  letGo();
}
const letGo = (): void => {
  for (const store of stores.values()) store.drop();
  forgetDrafts();
  tell({ done: undefined, toSay: [], refused: [], conflicts: [] });
};
const elsewhere = new BroadcastChannel("brigade-signed-out");
// Somebody else who signs out takes nothing of this person's with them.
elsewhere.onmessage = ({ data }) => data === writerNow() && letGo();

/** Where the name of a project waits that was not added. */
export const PROJECT_NAME = "project name";
/** Where what is said of a requirement waits until the board has it: what answers for a release that came out apart from the rest. */
export const markKeys = (team_ref: string, id: string, release?: string | undefined) => {
  const of = release ? ` ${release}` : "";
  return { is: `${team_ref} ${id} mark${of}`, does: `${team_ref} ${id} does${of}`, does_not: `${team_ref} ${id} does_not${of}` };
};

/** What somebody wrote is not lost with the act that was refused: it goes back to where it was written, or is shown. */
function keepText(store: Store, { act, draft }: Notice): Pick<Refused, "kept" | "written"> {
  const { team_ref } = store;
  const texts: { key: string; text: string; of: string }[] = [];
  const text = (key: string, text: string | undefined, of = "") => text && texts.push({ key: `${team_ref} ${key}`, text, of });
  let kept = "";
  if (act?.do === "comment" || act?.do === "comment-project" || act?.do === "comment-requirement") {
    text(`${act.id} comment`, act.text);
    kept = "Your comment is back in its box.";
  } else if (act?.do === "edit") {
    for (const field of TEXTS) text(`${act.id} ${field}`, act[field]?.is, act[field]?.was);
    kept = `Your text is still in its box on ${onProject(act.id) ? "the project's page" : "the work item"}.`;
  } else if (act?.do === "add") {
    // Both or neither: a title does not go to the description of another one that is being written.
    texts.push(...["title", "description"].map((name) => ({ key: `${team_ref} new ${name}`, text: act[name as "title"] ?? "", of: "" })));
    kept = "Its text is there when you add one again.";
  } else if (act?.do === "add-requirement") {
    texts.push(...(["title", "text"] as const).map((name) => ({ key: `${team_ref} ${act.project} new ${name === "text" ? "description" : name}`, text: act[name] ?? "", of: "" })));
    kept = "Its text is there when you add one again.";
  } else if (act?.do === "mark-requirement") {
    const keys = markKeys(team_ref, act.id, draft);
    // What was said for a release and only confirmed is on the page still, and nobody typed it here.
    const said = requirementOf(store.shown?.pages, store.now(act.id))?.one.coming ?? [];
    if (said.some(({ does, does_not }) => does === act.does && does_not === act.does_not)) return { written: [] };
    if (act.does) texts.push({ key: keys.does, text: act.does, of: "" });
    if (act.does_not) texts.push({ key: keys.does_not, text: act.does_not, of: "" });
    kept = "What you said is there when you say it again.";
  } else if (act?.do === "add-project") {
    text(PROJECT_NAME, act.name);
    kept = "Its name is there when you add one again.";
  }
  if (texts.length === 0) return { written: [] };
  // A work item that was not added has no box.
  const isThere = !act || !("id" in act) || store.isThere(act.id);
  if (!isThere || !keep(texts)) return { written: texts.flatMap(({ text }) => text || []) };
  if (act?.do === "mark-requirement") choose(markKeys(team_ref, act.id, draft).is, { is: act.is, ...(act.since && { since: act.since }) });
  if (act?.do === "add") {
    const { list, tags = [], roadmap = "", kind, assignee } = act;
    choose(`${team_ref} new`, {
      ...chosen<Choice>(`${team_ref} new`), list, tags: tags.join(", "), above: roadmap, kind: !!kind, assignee: assignee && "person_id" in assignee ? assignee.person_id : "",
    } satisfies Partial<Choice>);
  }
  return { kept, written: [] };
}

let here: string | undefined;
/** The page the person is on. */
export const pageNow = (): string | undefined => here;
/**
 * Says which page the person is on. What was refused is told of on the page where they were told: on the next one it is about
 * nothing there. Only a text that is nowhere else goes with them, and what came while another team's board was opening: no page
 * was there to tell of that.
 */
export function goneTo(page: string): void {
  isTelling = true;
  const isOther = page !== here;
  here = page;
  const refused = telling.refused.filter(({ written, unseen }) => !isOther || written.length > 0 || unseen);
  if (refused.length < telling.refused.length || refused.some(({ unseen }) => unseen)) tell({ refused: refused.map((one) => ({ ...one, unseen: false })) });
}
let isTelling = false;
/** No page is there any more that tells of anything, until the next one is. */
export const goneFrom = (): void => void (isTelling = false);

export const read = {
  toSay: (id: string): void => tell({ toSay: telling.toSay.filter((one) => one.id !== id) }),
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

addEventListener("blur", keepBoxes);
document.addEventListener("visibilitychange", () => document.visibilityState === "hidden" && keepBoxes());
addEventListener("pagehide", keepBoxes);
addEventListener("beforeunload", (event) => {
  keepBoxes();
  // What is on its way in a request that outlives the page needs nobody to stay.
  if (isHeld(telling) || [...stores.values()].some(({ waits }) => waits)) event.preventDefault();
});
