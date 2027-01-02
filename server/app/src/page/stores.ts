// Each team's board, for as long as the page is open, and what they have to tell. A board goes on sending what was done on
// it when somebody looks at another team's, so what it hears then is kept here and not in a part of the page.

import { byVersion, canAsk } from "../core/decisions.ts";
import { requirementOf } from "../core/project.ts";
import { useSyncExternalStore } from "react";
import { isDecided, TEXTS, type ActOn } from "../core/acts.ts";
import { isRenamed, settledBy } from "../core/texts.ts";
import { isGoingUp, nameIn, onUploads } from "../core/files.ts";
import { standing, wordsOf, type KeptAct } from "../core/kept.ts";
import { isOut } from "../core/ask.ts";
import { onGone } from "../core/leaving.ts";
import { bareId, ofRequirement, onProject } from "../core/named.ts";
import { RESUMED_FOR, Store, type Notice } from "../core/store.ts";
import type { ToSay, Wait } from "../shapes.ts";
import { choose, chosen, conflictKey, draftOf, forgetDrafts, type ForWhom, hasBox, isOnlyHere, isWriting, keep, keepBoxes, keepsAlso, moved, onDraft, onTaken, takeActs, takeDrafts, takeLeft, writerNow } from "./drafts.ts";
import { goOn, onKept, undone } from "./keeping.ts";
import { numbered } from "./looks.tsx";

/** What is chosen for a new work item, beside its texts. */
export interface Choice {
  list: string | undefined;
  assignee: string;
  tags: string;
  above: string;
  /** The board of another tool that it goes on too, "" for none, and nothing where nobody chose. */
  onto?: string | undefined;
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
  toSay: { store: Store; id: string; asks: ToSay; isOfSeveral?: boolean }[];
  refused: Refused[];
  /** Which of them the form that is open tells of. */
  inForm: number[];
  /** Edits that somebody else's came before. One is shown after the other, because each holds what somebody wrote. */
  conflicts: { key: number; store: Store; edit: ActOn<"edit"> }[];
  /** How many acts have not been answered, in every team. */
  unsent: number;
  /** Something that would be lost with the page. */
  holds: boolean;
}

const stores = new Map<string, Store>();
const listeners = new Set<() => void>();
let telling: Telling = { done: undefined, toSay: [], refused: [], inForm: [], conflicts: [], unsent: 0, holds: false };
let count = 0;

function tell(change: Partial<Telling>): void {
  const next = { ...telling, ...change };
  next.unsent = [...stores.values()].reduce((sum, { shown }) => sum + (shown?.unsent ?? 0), 0);
  next.holds = next.unsent > 0 || hasBox() || isHeld(next);
  if (Object.keys(change).length === 0 && next.unsent === telling.unsent && next.holds === telling.holds) return;
  telling = next;
  keepsAll();
  for (const listener of listeners) listener();
}
/** What is on its way, and what is told of because it has no place, is in the browser's storage until it is answered or read. */
const keepsAll = (): void => keepsAlso([...stores.values()].flatMap((store) => store.waiting()), telling.refused.flatMap(({ written }) => written));
/** Whether something somebody wrote is nowhere but on this page. */
const isHeld = ({ conflicts, refused }: Telling): boolean =>
  conflicts.length > 0 || isWriting() || isGoingUp() || refused.some(({ written }) => written.length > 0);
onDraft(() => tell({}));
onUploads(() => tell({}));

export function storeOf(team_ref: string): Store {
  let store = stores.get(team_ref);
  if (!store) {
    store = new Store(team_ref);
    stores.set(team_ref, store);
    const own = store;
    store.onNotice((notice) => heard(own, notice));
    store.subscribe(() => {
      keepsAll();
      tell({});
    });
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
  const { done } = telling;
  const isCorrected = !!notice.corrects && done?.store === store && done.notice.undo === notice.undo;
  if (notice.kind === "done") return !notice.corrects || isCorrected ? tell({ done: { store, notice } }) : undefined;
  if (notice.kind === "to say") {
    const now = (notice.to_say ?? []).map((one) => ({ store, ...one, isOfSeveral: notice.several !== undefined }));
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
  // Of several some may have been done all the same, and what says so has their undo.
  const stays = notice.kind === "refused" && notice.several !== undefined && !isCorrected;
  tell({ done: stays ? done : undefined, refused: [...telling.refused, { key, store, notice, kept, written: [...written, ...on], unseen: !isTelling || isOut(notice.code) }] });
}

onKept.add((store, id, field) => {
  const isOver = ({ store: its, notice: { act }, written }: Refused) => its === store && act?.do === "edit" && store.now(act.id) === id && !!act[field] && written.length === 0;
  if (telling.refused.some(isOver)) tell({ refused: telling.refused.filter((one) => !isOver(one)) });
});

/** Goes on with what was written on a page that is gone, on a board that is open: what was sent is sent again. */
export function goesOn(store: Store): void {
  if (!store.shown) return;
  const acts = takeActs(store.team_ref);
  // What puts a text back goes with it, or neither does.
  const isNew = ({ at, undoes }: KeptAct): boolean => Date.now() - (acts.find(({ act_id }) => act_id === undoes) ?? { at }).at < RESUMED_FOR;
  store.resume(acts.filter(isNew));
  const stands = new Set(standing(acts));
  const textsOf = (some: KeptAct[]) => some.flatMap(({ act, act_id }) => {
    // What was being written on something new goes with it.
    const id = act.do === "add" ? `new-${act_id}` : act.do === "add-requirement" ? ofRequirement(bareId(act.project), `new-${act_id}`) : undefined;
    return [...wordsOf(act), ...(id === undefined ? [] : takeDrafts(`${store.team_ref} ${id} `))];
  });
  const old = acts.filter((one) => !isNew(one) && one.undoes === undefined);
  const sent = textsOf(old.filter((one) => stands.has(one)));
  const back = textsOf(old.filter((one) => !stands.has(one)));
  if (sent.length > 0) shows("You sent this, and the page was closed before the server answered. Look whether it is on the board before you write it again.", sent);
  if (back.length > 0) shows("You sent this and took it back, and the page was closed before the server answered. Look whether it is on the board all the same.", back);
  // What was put back is on the board when only what puts it back went unheard: its writer believes it gone.
  const alone = acts.filter((one) => !isNew(one) && one.undoes !== undefined && !acts.some(({ act_id }) => act_id === one.undoes));
  for (const { act } of new Map(alone.map((one) => [one.undoes, one])).values()) {
    const id = "id" in act ? act.id : undefined;
    const item = store.shown.byId.get(id ?? "");
    // No project's page is read yet, and the board has the name of each.
    const on = onProject(id ?? "");
    const project = on && store.shown.projects?.find((one) => one.id === on.project)?.name;
    const what = item ? `${numbered(item)}, "${item.title}"` : project && `${on.requirement ? "a requirement of" : "the project"} "${project}"`;
    shows(`You took back what you did, and the page was closed before the server answered. Look whether it is still on the board${what ? `: ${what}` : ""}.`, [], { store, id });
  }
  goOn(store);
}
const shows = (text: string, written: string[], { store, id }: { store?: Store; id?: string | undefined } = {}): void =>
  tell({ refused: [...telling.refused, { key: count++, ...(store && { store }), notice: { kind: "not undone", text, id }, written, unseen: !isTelling }] });
onTaken(() => {
  // What has no box in this page is shown, once.
  const left = takeLeft();
  if (left.length > 0) shows("You wrote this before, and it has no place on the board any more.", left);
  for (const store of stores.values()) goesOn(store);
});

/** Lets go of everything this person did and wrote and has not sent, here and in every other tab. */
export function leaveNothing(): void {
  elsewhere.postMessage(writerNow());
  letGo(true);
}
/** `isAll`: what other tabs of theirs have in the browser's storage too. */
const letGo = (isAll: boolean): void => {
  for (const store of stores.values()) store.drop();
  forgetDrafts(isAll);
  tell({ done: undefined, toSay: [], refused: [], conflicts: [] });
};
const elsewhere = new BroadcastChannel("brigade-signed-out");
// Somebody else who signs out takes nothing of this person's with them. Nor does this tab touch what the others have stored: one that slept can
// hear of it only when they are signed in again and write. For what the tab that said so did not come to there is the mark.
const isOutNow = (id: string): void => void (id === writerNow() && letGo(false));
elsewhere.onmessage = ({ data }) => isOutNow(data);
onGone(isOutNow);

/** Where the name of a project waits that was not added. */
export const PROJECT_NAME = "project name";
/** Where what is said of a requirement waits until the board has it: what answers for a release that came out apart from the rest. */
export const markKeys = (team_ref: string, id: string, release?: string | undefined) => {
  const of = release ? ` ${release}` : "";
  return { is: `${team_ref} ${id} mark${of}`, does: `${team_ref} ${id} does${of}`, does_not: `${team_ref} ${id} does_not${of}` };
};

/** What is waited on now, as somebody chose it. */
export interface NextOf {
  is: "nothing" | "person" | "item";
  wait?: Wait;
}
const nextOf = (next: Wait[] | undefined): { next?: NextOf } => {
  const wait = next?.[0];
  return next ? { next: wait ? { is: "member" in wait ? "person" : "item", wait } : { is: "nothing" } } : {};
};
/** What is chosen of an answer that is not sent: an option by its words, and none of them for words of one's own. */
export interface Answering {
  option?: string;
  next?: NextOf | undefined;
  /** What settled the question when it was begun, or when its writer was last shown that: they have seen nothing that came since. */
  over?: string[];
  /** An answer of theirs was refused, because of another one that this page may not have yet. */
  isTold?: boolean;
}
export const answerKeys = (team_ref: string, id: string, version: string) => {
  const key = (name: string) => `${team_ref} ${id} ${name} ${version}`;
  return { is: key("answer"), own: key("answer_own"), why: key("answer_why") };
};
export const withdrawKey = (team_ref: string, id: string, version: string): string => `${team_ref} ${id} withdraw ${version}`;
/** What is chosen of a decision that is not written down yet: how many things were turned down, beside what is waited on. */
export interface Deciding {
  not: number;
  next?: NextOf | undefined;
}
export const decideKeys = (team_ref: string, id: string) => {
  const key = (name: string) => `${team_ref} ${id} decides ${name}`;
  return { is: key("is"), question: key("question"), chosen: key("chosen"), why: key("why"), not: (nth: number) => key(`not ${nth}`), why_not: (nth: number) => key(`why_not ${nth}`) };
};

/** What is chosen of a question that is not put yet: how many options it has, which is recommended, and whom it asks. */
export interface Asking {
  options: number;
  recommended?: number | undefined;
  of?: string | undefined;
}
export const askKeys = (team_ref: string, id: string) => {
  const key = (name: string) => `${team_ref} ${id} asks ${name}`;
  return { is: key("is"), question: key("question"), option: (nth: number) => key(`option ${nth}`), why: (nth: number) => key(`why ${nth}`) };
};

/**
 * Whether the page offers the form that this was written in, by what it knows by now: nobody is asked about work that has ended, and a question
 * that somebody answered is not withdrawn any more. Nobody is sent back to a form that can only be refused, or that reaches nobody.
 */
export function isOffered(store: Store, { act, reason }: Notice): boolean {
  const { shown } = store;
  if (act?.do === "add-decision" && !isDecided(act)) return !!shown && canAsk(shown, store.now(act.id));
  if (act?.do !== "withdraw-decision") return true;
  const id = store.now(act.id);
  const { project, requirement } = onProject(id) ?? {};
  const comments = requirement ? store.wholeRequirement(id)?.comments : project ? shown?.pages.get(project)?.comments : store.whole(id)?.comments;
  return reason !== "answered_already" && (byVersion(comments ?? [], store.now(act.version))?.decision.reads ?? "open") === "open";
}

/** What somebody wrote is not lost with the act that was refused: it goes back to where it was written, or is shown. */
function keepText(store: Store, notice: Notice): Pick<Refused, "kept" | "written"> {
  const { act, draft, reason } = notice;
  const { team_ref } = store;
  const texts: { key: string; text: string; of: string }[] = [];
  const text = (key: string, text: string | undefined, of = "") => text && texts.push({ key: `${team_ref} ${key}`, text, of });
  let kept = "";
  if (act?.do === "comment" || act?.do === "comment-project" || act?.do === "comment-requirement") {
    // How it names its files is nothing that somebody wrote.
    const names = act.do === "comment" ? (act.files ?? []).map(nameIn) : [];
    text(`${act.id} comment`, names.reduceRight((text, name) => (text.endsWith(name) ? text.slice(0, -name.length).trimEnd() : text), act.text) || " ");
    kept = "Your comment is back in its box.";
    if (act.do === "comment" && act.files && store.isThere(act.id)) {
      // Another one is being written by now: what went with this one goes with that one, and nobody has to find it again.
      const at = `${team_ref} ${act.id} comment`;
      const had = chosen<ForWhom>(at);
      choose(at, { ...had, files: [...act.files, ...(had.files ?? [])] } satisfies ForWhom);
      const { text } = texts[0]!;
      const now = draftOf(at)?.text.trim();
      if (now && now !== text.trim()) return { kept: `${act.files.length === 1 ? "Its file goes" : "Its files go"} with the comment that you are writing now.`, written: text.trim() ? [text] : [] };
    }
  } else if (act?.do === "edit" && settledBy(act)) {
    // What was kept as it was is on the board still, beside the others.
    if (draft) {
      const { is, settles } = act[settledBy(act)!]!;
      text(`${act.id} ${draft}`, is, settles!.join(" "));
      kept = "What you wrote is there when you open the texts again.";
    }
  } else if (act?.do === "edit") {
    for (const field of TEXTS) text(`${act.id} ${field}`, act[field]?.is, act[field]?.was);
    kept = isRenamed(act) ? "What you wrote is there when you rename it again." : `Your text is still in its box on ${onProject(act.id) ? "the project's page" : "the work item"}.`;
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
  } else if (act?.do === "answer-decision") {
    const keys = answerKeys(team_ref, act.id, act.version);
    const { text: option, why } = act.options?.[0] ?? {};
    if (act.answer) texts.push({ key: keys.own, text: act.answer, of: "" });
    if (why) texts.push({ key: keys.why, text: why, of: "" });
    // Nothing need be written in an answer: what was chosen is there again all the same.
    const isFree = chosen<Answering>(keys.is).option === undefined;
    if (isFree && keep(texts)) {
      const isTold = reason === "answered_already";
      choose(keys.is, { option: option ?? "", ...nextOf(act.next), over: act.over ?? [], ...(isTold && { isTold }) } satisfies Answering);
    }
    else return { written: [option, why, act.answer].flatMap((text) => text || []) };
    return { kept: "Your answer is there still.", written: [] };
  } else if (act?.do === "withdraw-decision") {
    texts.push({ key: withdrawKey(team_ref, act.id, act.version), text: act.why, of: "" });
    kept = "What you wrote is there when you withdraw it again.";
  } else if (act?.do === "add-decision" && !isDecided(act)) {
    const keys = askKeys(team_ref, act.id);
    const pairs: [string, string | undefined][] = [[keys.question, act.question], ...(act.options ?? []).flatMap(({ text, why }, nth): [string, string | undefined][] => [[keys.option(nth), text], [keys.why(nth), why]])];
    texts.push(...pairs.flatMap(([key, text]) => (text ? [{ key, text, of: "" }] : [])));
    kept = "What you wrote is there when you ask again.";
  } else if (act?.do === "add-decision") {
    const keys = decideKeys(team_ref, act.id);
    const [is, ...not] = act.options ?? [];
    const pairs: [string, string | undefined][] = [[keys.question, act.question], [keys.chosen, is?.text], [keys.why, is?.why], ...not.flatMap(({ text, why }, nth): [string, string | undefined][] => [[keys.not(nth), text], [keys.why_not(nth), why]])];
    texts.push(...pairs.flatMap(([key, text]) => (text ? [{ key, text, of: "" }] : [])));
    kept = "What you wrote is there when you write it down again.";
  } else if (act?.do === "add-project") {
    text(PROJECT_NAME, act.name);
    kept = "Its name is there when you add one again.";
  }
  if (texts.length === 0) return { written: [] };
  // A work item that was not added has no box.
  const isThere = !act || !("id" in act) || store.isThere(act.id);
  if (!isThere || !isOffered(store, notice) || !keep(texts)) return { written: texts.flatMap(({ text }) => (text.trim() ? text : [])) };
  if (act?.do === "comment" && act.for) choose(`${team_ref} ${act.id} comment`, { ...chosen<ForWhom>(`${team_ref} ${act.id} comment`), person: act.for } satisfies ForWhom);
  if (act?.do === "mark-requirement") choose(markKeys(team_ref, act.id, draft).is, { is: act.is, ...(act.since && { since: act.since }), ...(act.corrects && { corrects: act.corrects }) });
  if (act?.do === "add-requirement" && act.heading) choose(`${team_ref} ${act.project} new`, { heading: act.heading });
  if (act?.do === "add-decision" && !isDecided(act)) {
    const { options = [], of } = act;
    const nth = options.findIndex(({ recommended }) => recommended);
    choose(askKeys(team_ref, act.id).is, { options: options.length, ...(nth >= 0 && { recommended: nth }), ...(of && "person_id" in of && { of: of.person_id }) } satisfies Asking);
  } else if (act?.do === "add-decision") choose(decideKeys(team_ref, act.id).is, { not: Math.max(0, (act.options?.length ?? 0) - 1), ...nextOf(act.next) } satisfies Deciding);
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
  toSay: (...ids: string[]): void => tell({ toSay: telling.toSay.filter((one) => !ids.includes(one.id)) }),
  done: (): void => tell({ done: undefined }),
  refused: (key: number): void => tell({ refused: telling.refused.filter((one) => one.key !== key) }),
  /** Somebody settles a text anew, or lets go of what they wrote for that: what is told of the time before is true no more. */
  settling: (store: Store, id: string, field: (typeof TEXTS)[number]): void => {
    const isOver = ({ store: its, notice: { act }, written }: Refused) => its === store && act?.do === "edit" && store.now(act.id) === id && settledBy(act) === field && written.length === 0;
    if (telling.refused.some(isOver)) tell({ refused: telling.refused.filter((one) => !isOver(one)) });
  },
  inForm: (inForm: number[]): void => tell({ inForm }),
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
  // What somebody wrote is there when they open the board again, and nobody is asked to stay for it. A change with no words in it is not.
  const isLost = (store: Store) => store.waits && (isOnlyHere() || store.isMoving);
  if ((isHeld(telling) && isOnlyHere()) || isGoingUp() || [...stores.values()].some(isLost)) event.preventDefault();
});
