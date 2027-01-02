// What somebody is writing and has not sent. It outlives the part of the page it is written in, and while there is any,
// the page never loads itself anew.

import { useCallback, useSyncExternalStore } from "react";
import { oneLine } from "../core/acts.ts";
import type { Added } from "../core/files.ts";
import { dropOld, isAnyKept, letGoOf, OwnEntry, standing, wordsOf, type Entry, type KeptAct } from "../core/kept.ts";

export interface Draft {
  text: string;
  /**
   * The text it was begun on. The server holds a change against this one, however long the draft has waited: held against
   * the newest text, an old draft would replace what somebody else wrote meanwhile, and nobody would hear of it.
   */
  of: string;
  // The rest is a title's and a description's, which keep themselves: `keeping.ts`.
  /** What is on its way to the board. */
  sent?: string;
  /** Names the write that carries it. */
  write?: string;
  /** What was on its way when the page was loaded anew: whether it arrived is for the board to say. */
  tried?: string;
  /** The edit it belongs to, which is told of and put back as one. */
  edit?: string;
  /** Its writer is done with it, and it stays only until it is answered. */
  left?: boolean;
  /** Its writer left the window while a write was on its way: the rest is due once that is answered. */
  due?: boolean;
  /** The board had somebody else's text when some of it was written, so no more of it is until it is left. */
  met?: boolean;
  /** What the board did not take, and why. */
  refused?: { text: string; why: string };
}

const drafts = new Map<string, Draft>();
/** What was chosen beside a text that is not sent: a list, tags. */
const choices = new Map<string, object>();
const listeners = new Set<() => void>();
const changed = () => {
  store();
  for (const listener of listeners) listener();
};

// The browser's own storage has them too (`core/kept.ts`), until they are sent: for a tab that is closed, a browser that stops, and a
// sign-in that leads away and back. They are one person's: nobody else who signs in in that browser gets them.

let own = new OwnEntry<Draft>();
let writer: string | undefined;
/** When each was written: what is only read again gets no older and no newer. */
const since = new Map<string, { of: unknown; at: number }>();
/** What was sent and not answered, on the boards that are open here and on those that are not yet. */
let sending: KeptAct[] = [];
let waiting: KeptAct[] = [];
let left: [text: string, at: number][] = [];
/** The same, which no page has shown yet. */
let untold: [text: string, at: number][] = [];
/** What was taken up from a page that is gone, for as long as nobody has written on. */
const resting = new WeakSet<Draft>();
/** Whether the browser has all of it. */
let isStored = true;

const at = (key: string, of: unknown): number => {
  const had = since.get(key);
  if (had && had.of === of) return had.at;
  const now = Date.now();
  since.set(key, { of, at: now });
  return now;
};

function store(): void {
  if (writer === undefined) return;
  // A full storage is no reason to stop anybody from writing: the page has the text.
  isStored = own.write({
    writer, acts: [...waiting, ...sending], left: [...left, ...untold],
    drafts: [...drafts].map(([key, draft]) => [key, draft, at(key, draft.text)]),
    choices: [...choices].map(([key, choice]) => [key, choice, at(`choice ${key}`, JSON.stringify(choice))]),
  });
}
/** Whether what is written here would be gone with the page: the browser did not take it. */
export const isOnlyHere = (): boolean => !isStored;

/** Whether the browser keeps a text, and nobody has said who is here. */
export const isSomebodys = (): boolean => writer === undefined && isAnyKept();

/** Hears of what was written on pages that are gone, when it is here. */
let heard: () => void = () => {};
export const onTaken = (hears: () => void): void => void (heard = hears);

/** Takes up what this person, by their account's id, wrote in this browser before, and shows nothing of what anybody else did. */
export function writes(person: string): void {
  if (writer === person) return;
  // What the one before wrote here stays theirs, for when they are back.
  if (writer !== undefined) {
    store();
    own.leave();
    own = new OwnEntry<Draft>();
  }
  writer = person;
  clear();
  dropOld();
  own.ofTab(person, take);
  changed();
  heard();
  void own.ofGone(person, (entry) => {
    // Somebody else may be here by now.
    if (writer !== person) throw new Error("it is another person's page");
    take(entry);
    changed();
    heard();
  }).catch(() => {});
}

function clear(): void {
  drafts.clear();
  choices.clear();
  since.clear();
  [sending, waiting, left, untold] = [[], [], [], []];
}

function take(entry: Entry<Draft>): void {
  const leaves = (text: string, at: number) => text.trim() !== "" && ![...left, ...untold].some(([had]) => had === text) && untold.push([text, at]);
  const puts = (key: string, draft: Draft, written: number) => {
    const had = drafts.get(key);
    // One text has one box. The one that is in it stays, and the other is shown.
    if (had && isWritten(had) && had.text !== draft.text) return void leaves(draft.text, written);
    drafts.set(key, draft);
    resting.add(draft);
    since.set(key, { of: draft.text, at: written });
  };
  for (const [key, choice, written] of entry.choices) {
    // What goes with a text that is not put in its box does not go with the other one that is there.
    const had = drafts.get(key);
    if (choices.has(key) || (had && isWritten(had) && !entry.drafts.some(([its, { text }]) => its === key && text === had.text))) continue;
    choices.set(key, choice);
    since.set(`choice ${key}`, { of: JSON.stringify(choice), at: written });
  }
  const isSent = (id: string) => entry.acts.some(({ act_id }) => id === `new-${act_id}` || id.endsWith(`:new-${act_id}`));
  for (const [key, draft, written] of entry.drafts) {
    if (CONFLICT.test(key)) continue;
    // The page that is gone had not heard which id the server gave the new work item. One that is sent again gets it here.
    const { sent, write: _, left: __, ...rest } = draft;
    if (UNNAMED.test(key) && !isSent(key.split(" ")[1]!)) leaves(draft.text, written);
    else puts(key, sent === undefined ? rest : { ...rest, tried: sent }, written);
  }
  // The two texts of a conflict were shown by the page that is gone: this one goes on with the edit, and the server
  // finds the conflict again. One edit has one text, so a second one is told of.
  for (const [key, draft, written] of entry.drafts) if (CONFLICT.test(key)) puts(key.replace(CONFLICT, " "), draft, written);
  waiting.push(...entry.acts.filter(({ act_id }) => ![...waiting, ...sending].some((one) => one.act_id === act_id)));
  for (const [text, written] of entry.left) leaves(text, written);
}

/** Whether acts were taken up since the storage was last written: it has those still. */
let isTaken = false;
/** What was sent on a board and not answered, for the page that sends it again. */
export function takeActs(team_ref: string): KeptAct[] {
  const all = waiting.filter((one) => one.team_ref === team_ref);
  waiting = waiting.filter((one) => one.team_ref !== team_ref);
  isTaken ||= all.length > 0;
  return all;
}
/** What is on its way now, and what is shown because it has no place: each is kept until it is answered, or read. */
export function keepsAlso(acts: KeptAct[], texts: string[]): void {
  const next = texts.map((text): [string, number] => [text, left.find(([had]) => had === text)?.[1] ?? Date.now()]);
  if (!isTaken && JSON.stringify([acts, next]) === JSON.stringify([sending, left])) return;
  isTaken = false;
  [sending, left] = [acts, next];
  store();
}
/** The texts that have no place on the board any more, for the page that shows them now. */
export function takeLeft(): string[] {
  const texts = untold.map(([text]) => text);
  left.push(...untold);
  untold = [];
  return texts;
}

/** Whose texts these are. A tab that was loaded while nobody was signed in has them in the browser's storage alone. */
export const writerNow = (): string | undefined => writer ?? own.writerBefore;

/** Lets go of everything that this page has, and with `isAll` of what their other pages have stored: the person signs out. */
export function forgetDrafts(isAll: boolean): void {
  const who = writerNow();
  clear();
  own.forget();
  if (isAll && who !== undefined) letGoOf(who);
  changed();
}

/** Takes the texts that were written on something that is gone. */
export function takeDrafts(on: string): string[] {
  const all = [...drafts].filter(([key]) => key.startsWith(on));
  for (const [key] of all) drafts.delete(key);
  if (all.length > 0) changed();
  return all.map(([, draft]) => draft).filter(isWritten).map(({ text }) => text);
}

/** What the keys of written texts that begin like this end with. */
export const writtenOn = (begins: string): string[] =>
  [...drafts].flatMap(([key, draft]) => (key.startsWith(begins) && isWritten(draft) ? key.slice(begins.length) : []));

const UNNAMED = /^\S+ (?:requirement:\S+:)?new-/;
const CONFLICT = / conflict \d+ /;
/** Where the texts of an edit wait that somebody else's came before. */
export const conflictKey = (team_ref: string, id: string, key: number): string => `${team_ref} ${id} conflict ${key}`;

export const onDraft = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

export const draftOf = (key: string): Draft | undefined => drafts.get(key);
export const useDraftOf = (key: string): Draft | undefined => useSyncExternalStore(onDraft, () => drafts.get(key));
/** The texts of a team that were on their way when the page was loaded anew. */
export const triedOn = (team_ref: string): string[] =>
  [...drafts].filter(([key, { tried }]) => tried !== undefined && key.startsWith(`${team_ref} `)).map(([key]) => key);
export function putDraft(key: string, draft: Draft | undefined): void {
  if (draft) drafts.set(key, draft);
  else drafts.delete(key);
  changed();
}

/** A draft, what sets it, and the text it was begun on: `of`, when there is no draft yet. */
export function useDraft(key: string, of = ""): [draft: string | undefined, set: (text: string | undefined) => void, of: string] {
  const draft = useSyncExternalStore(onDraft, () => drafts.get(key));
  const set = useCallback(
    (text: string | undefined) => {
      if (text === undefined) drafts.delete(key);
      else drafts.set(key, { text, of: drafts.get(key)?.of ?? of });
      changed();
    },
    [key, of],
  );
  return [draft?.text, set, draft?.of ?? of];
}

/** Where one text waits that somebody writes from several: `text` is the field, or its whole key. */
export const fromBoth = (text: string): string => `${text} from both`;

/** Everything that is written and not sent, for a page that cannot show it where it belongs. */
let written: string[] = [];
export function useWritten(): string[] {
  return useSyncExternalStore(onDraft, () => {
    const now = [...drafts.values()].filter((draft) => isWritten(draft) && draft.text !== draft.of).map(({ text }) => text);
    if (now.length !== written.length || now.some((text, at) => text !== written[at])) written = now;
    return written;
  });
}

/** The same with what was sent and not answered, for a page that has no board to say so. */
let unanswered: string[] = [];
export function useUnanswered(): string[] {
  const written = useWritten();
  return useSyncExternalStore(onDraft, () => {
    const sent = standing([...waiting, ...sending]).flatMap(({ act }) => wordsOf(act));
    const now = [...new Set([...written, ...left.map(([text]) => text), ...untold.map(([text]) => text), ...sent])];
    if (now.length !== unanswered.length || now.some((text, at) => text !== unanswered[at])) unanswered = now;
    return unanswered;
  });
}
/** Whom a comment is for that is not sent, beside its text. */
export interface ForWhom {
  person?: string;
  /** What goes with it, which is at the server and on no work item yet. */
  files?: Added[];
}
export const chosen = <Of extends object>(key: string): Partial<Of> => (choices.get(key) as Partial<Of>) ?? {};
export function choose(key: string, choice: object | undefined): void {
  if (choice) choices.set(key, choice);
  else choices.delete(key);
  changed();
}
/** What was chosen beside a text, and what sets it. */
export function useChoice<Of extends object>(key: string): [choice: Of | undefined, set: (choice: Of | undefined) => void] {
  const choice = useSyncExternalStore(onDraft, () => choices.get(key)) as Of | undefined;
  return [choice, useCallback((choice) => choose(key, choice), [key])];
}

const isWritten = (draft: Draft | undefined): boolean => !!draft && draft.text.trim() !== "";

/** Keeps texts as drafts, all of them or none: none when another is being written in the place of one. */
export function keep(texts: { key: string; text: string; of: string }[]): boolean {
  if (texts.some(({ key, text }) => isWritten(drafts.get(key)) && drafts.get(key)!.text.trim() !== text.trim())) return false;
  for (const { key, text, of } of texts) drafts.set(key, { ...drafts.get(key), text, of });
  changed();
  return true;
}

/** The drafts of a work item go with it when it gets another id, and what was chosen beside them. */
export function moved(from: string, to: string): void {
  if (from === to) return;
  for (const [key, draft] of [...drafts]) {
    if (!key.startsWith(from)) continue;
    drafts.delete(key);
    drafts.set(to + key.slice(from.length), draft);
    store();
  }
  for (const [key, choice] of [...choices]) {
    if (!key.startsWith(from)) continue;
    choices.delete(key);
    choices.set(to + key.slice(from.length), choice);
    store();
  }
}

/**
 * Whether somebody writes on this page: one that is on its way is the act's that carries it, and one that a page before this one left is
 * in the browser's storage, where the page after this one finds it too.
 */
export const isWriting = (): boolean =>
  [...drafts.values()].some((draft) => oneLine(draft.text) !== oneLine(draft.sent ?? draft.of) && !(isStored && resting.has(draft)));

/** The boxes of texts that keep themselves, for as long as each is on the page: what has the text in it kept. */
const boxes = new Set<() => void>();
export function box(keep: () => void): () => void {
  boxes.add(keep);
  changed();
  return () => {
    boxes.delete(keep);
    changed();
  };
}
export const hasBox = (): boolean => boxes.size > 0;
/** Somebody leaves the window: what they typed so far is on the board when they, or a session they ask, look there. */
export const keepBoxes = (): void => boxes.forEach((keep) => keep());

/** Whether a text that keeps itself is not on the board: refused, or beside another one that nobody has chosen from yet. */
const isLeftOver = (): boolean =>
  [...drafts].some(([key, { text, of, sent }]) => /^\S+ (?!new )\S+(?: conflict \d+)? (?:title|description|out_of_scope)$/.test(key) && oneLine(text) !== oneLine(sent ?? of));

/**
 * Waits until every text that is on its way has been answered, for as long as somebody waits gladly. False when one of them
 * is not on the board.
 */
export async function whenAnswered(): Promise<boolean> {
  const waits = () => [...drafts.values()].some(({ sent }) => sent !== undefined);
  for (const end = Date.now() + 5000; waits() && Date.now() < end; ) {
    // What is written after an answer is on its way by the time this goes on.
    await new Promise<void>((then) => {
      const done = () => {
        clearTimeout(timer);
        off();
        then();
      };
      const timer = setTimeout(done, end - Date.now());
      const off = onDraft(done);
    });
  }
  return !waits() && !isLeftOver();
}
