// A title and a description keep themselves (ADR 0067). What is typed is in the tab's storage with every key. It goes to
// the board when its writer leaves the text, when they leave the window, and after half a minute without a key; never at
// every pause, because each time the whole text goes to every member's folder, and is read there by sessions.
//
// Until the server has answered, a text stays a draft: whatever happens to the page, to the network or to a sign-in, it is
// there again. One write of a text is on its way at a time, and the next one goes on from what that one put on the board.

import { oneLine, TEXTS, type ActOn } from "../core/acts.ts";
import { isOut } from "../core/ask.ts";
import type { Notice, Store } from "../core/store.ts";
import { draftOf, putDraft, triedOn, type Draft } from "./drafts.ts";

export type Field = (typeof TEXTS)[number];

/** How long somebody stops before what they wrote so far goes to the board. */
export const PAUSE = 30_000;

export const keyOf = (store: Store, id: string, field: Field): string => `${store.team_ref} ${store.now(id)} ${field}`;

/** A text as it is sent. */
export const clean = (field: Field, text: string): string => (field === "title" ? oneLine(text) : text.trim());

/** Whether there is something in a draft that is not on the board and not on its way there. */
export const isUnkept = (field: Field, draft: Draft | undefined): boolean =>
  !!draft && clean(field, draft.text) !== (draft.sent ?? draft.of);

/** The server composes a text and takes out of it what nobody sees, or what looks like its own tags: it is still the same. */
const plain = (field: Field, text: string): string =>
  clean(field, text.replace(/\r\n?/g, "\n").normalize("NFC").replaceAll("&lt;", "<").replace(/[^\P{Cc}\n\t]|[\p{Cf}\u034f]/gu, ""));
const isSame = (field: Field, one: string | undefined, other: string): boolean =>
  one !== undefined && (one === other || plain(field, one) === plain(field, other));

/** Whether the board has another text by now than the one this draft goes on from. */
export const isOthers = (field: Field, draft: Draft, board: string): boolean =>
  ![draft.of, draft.sent, draft.tried].some((text) => isSame(field, text, board));

/** What the box shows: what was typed or, where nothing was, what the board has now. */
export const textIn = (field: Field, draft: Draft | undefined, board: string): string =>
  draft && (isUnkept(field, draft) || !isOthers(field, draft, board)) ? draft.text : board;

const onBoard = (store: Store, id: string, field: Field): string | undefined => store.textOf(id, field);

/** The work items of which a text was kept while they are open here. */
const kept = new Set<string>();
const itemOf = (store: Store, id: string): string => `${store.team_ref} ${store.now(id)}`;
export const isKept = (store: Store, id: string): boolean => kept.has(itemOf(store, id));
export const forgetKept = (store: Store, id: string): void => void kept.delete(itemOf(store, id));

/** The texts that are on the page. */
const shown = new Map<string, number>();
export const isShown = (key: string): boolean => shown.has(key);
export function shows(key: string): () => void {
  shown.set(key, (shown.get(key) ?? 0) + 1);
  return () => {
    const left = shown.get(key)! - 1;
    if (left > 0) shown.set(key, left);
    else shown.delete(key);
  };
}

/** What stands in the place of a text that was left before all of it was on the board. */
export const textLeft = (field: Field, draft: Draft | undefined, board: string): string =>
  draft?.left && isUnkept(field, draft) ? clean(field, draft.text) : board;

/** Takes what somebody typed. */
export function type(store: Store, id: string, field: Field, text: string): void {
  const key = keyOf(store, id, field);
  const board = onBoard(store, id, field) ?? "";
  let draft = draftOf(key);
  // Nothing of theirs is in it yet, so it goes on from what they see. It is another edit then: putting back what was there
  // before the first one would take away what somebody else wrote in between.
  if (draft && !isUnkept(field, draft) && isOthers(field, draft, board)) draft = undefined;
  // All that is written until the text is left is one edit.
  const edit = (!draft?.left && draft?.edit) || crypto.randomUUID();
  kept.delete(itemOf(store, id));
  putDraft(key, { of: board, ...draft, text, edit, left: false, due: false });
}

/** A page that is gone may have brought a write to the board and not have heard of it: the draft then goes on from there. */
export function arrived(store: Store, id: string, field: Field): void {
  const key = keyOf(store, id, field);
  const draft = draftOf(key);
  const board = onBoard(store, id, field);
  if (draft?.tried === undefined || board === undefined || !isSame(field, draft.tried, board)) return;
  const { tried: of, ...rest } = draft;
  putDraft(key, clean(field, draft.text) === of ? undefined : { ...rest, of });
}

/** Has what was on its way when a page went kept by the next one, whatever that shows: its writer has left it. */
export function goOn(store: Store): void {
  for (const key of triedOn(store.team_ref)) {
    const [, id, field] = key.split(" ") as [string, string, Field];
    whenRead(store, id, field, () => draftOf(key)?.tried !== undefined && keep(store, id, field, true));
  }
}

/** Goes on once a text is read, or once it is known that there is none: what nobody has open here is not held, and that is no empty text. */
export function whenRead(store: Store, id: string, field: Field, then: (text: string | undefined) => void): void {
  const over = store.opened(id);
  let off = () => {};
  const read = (): boolean => {
    const text = onBoard(store, id, field);
    if (text === undefined && !store.isMissing(store.now(id))) return false;
    off();
    over();
    then(text);
    return true;
  };
  if (!read()) off = store.subscribe(read);
}

/** Has a text kept, when there is something to keep. `left`: its writer has left it, and the edit is over. */
export function keep(store: Store, id: string, field: Field, left: boolean): void {
  arrived(store, id, field);
  const key = keyOf(store, id, field);
  const draft = draftOf(key);
  if (!draft) return;
  // The next write waits for the answer to this one, and an edit that is over is written to its end then.
  if (draft.sent !== undefined) {
    if (!left) return isUnkept(field, draft) ? putDraft(key, { ...draft, due: true }) : undefined;
    over(store, key, draft);
    const { edit, sent } = draft;
    if (!edit || !isUnkept(field, draft)) return;
    // This one is another edit than the one that is on its way, and is put back before it.
    const act: ActOn<"edit"> = { do: "edit", id: store.now(id), [field]: { was: sent, is: clean(field, draft.text) } };
    return store.waitsWith(edit, act, () => {
      const now = draftOf(key);
      if (now?.sent !== undefined && now.edit === edit) putDraft(key, { ...now, text: now.sent });
    });
  }
  const is = clean(field, draft.text);
  if (is === draft.of) return left ? over(store, key, draft) : undefined;
  if (field === "title" && !is) {
    if (!left) return;
    over(store, key, draft);
    return store.say("A title cannot be empty, so it is as it was.", false);
  }
  // It has to be said first what is another, and the page asks for that where the text was.
  if (store.isHeld(id)) return putDraft(key, { ...draft, left: false });
  // The same text would be refused for the same reason.
  if (draft.refused?.text === is) return;
  const board = onBoard(store, id, field);
  // Both texts are shown, and never while one of them is being written.
  if (!left && (draft.met || (board !== undefined && isOthers(field, draft, board)))) return;
  const { refused: _, tried: __, met: ___, due: ____, edit = crypto.randomUUID(), ...rest } = draft;
  const write = crypto.randomUUID();
  putDraft(key, { ...rest, edit, sent: is, write, left });
  const act: ActOn<"edit"> = { do: "edit", id: store.now(id), [field]: { was: draft.of, is } };
  store.act(act, { edit, heard: (refusal) => heard(store, id, field, write, refusal) });
  if (left) store.edited(edit);
}

function over(store: Store, key: string, draft: Draft): void {
  // One that is on its way stays until it is answered.
  putDraft(key, draft.sent === undefined ? undefined : { ...draft, left: true });
  if (draft.edit !== undefined) store.edited(draft.edit);
}

/** Hears that a text is on the board: one that was refused before is no longer to be told of. */
export const onKept = new Set<(store: Store, id: string, field: Field) => void>();

/** What became of a write. True when nobody else has to say it. */
function heard(store: Store, id: string, field: Field, by: string, refusal: Notice | undefined): boolean {
  const key = keyOf(store, id, field);
  const draft = draftOf(key);
  if (draft?.sent === undefined || draft.write !== by) return false;
  const { sent, write: _, ...rest } = draft;
  const hasMore = clean(field, draft.text) !== sent;
  if (!refusal) {
    for (const hear of onKept) hear(store, store.now(id), field);
    if (shown.has(key)) kept.add(itemOf(store, id));
    putDraft(key, draft.left && !hasMore ? undefined : { ...rest, of: sent });
    if ((draft.left || draft.due) && hasMore) keep(store, id, field, !!draft.left);
    return true;
  }
  // The sign-in is over, or the server was silent for an hour: the text is as good as before.
  const again = !refusal.conflict && (!refusal.code || isOut(refusal.code));
  // More was typed than was refused. It is the whole text that is to be taken, refused or shown beside the other one.
  if (draft.left && hasMore && !again) {
    putDraft(key, rest);
    keep(store, id, field, true);
    return true;
  }
  if (draft.edit) store.waitsNoMore(draft.edit);
  if (refusal.conflict) {
    // Whoever is still writing sees that there is another text, and both of them once they leave theirs.
    putDraft(key, draft.left ? undefined : { ...rest, met: true });
    return !draft.left;
  }
  // With no work item there is no box: what was written is shown with the refusal.
  if (!again && !store.isThere(id)) {
    putDraft(key, undefined);
    return false;
  }
  const next: Draft = { ...rest, left: false, ...(again ? {} : { refused: { text: sent, why: refusal.text } }) };
  // One that is put right after it was left is another edit: something else may have been done meanwhile.
  if (draft.left) delete next.edit;
  putDraft(key, next);
  // Beside its box it is said in any case. Whoever left the text heard that it was edited, and hears that it was not.
  if (!again && !draft.left) return true;
  // What is said to be in its box is all of it.
  if (refusal.act?.do === "edit") refusal.act = { ...refusal.act, [field]: { was: draft.of, is: clean(field, draft.text) } };
  return false;
}

/** An edit was put back. What is left of it does not come any more, and what was typed after it goes on from what is there now. */
export function undone(store: Store, act: ActOn<"edit">, edit: string | undefined): void {
  for (const field of TEXTS) {
    const [text, key] = [act[field], keyOf(store, act.id, field)];
    const draft = draftOf(key);
    if (!text || !draft) continue;
    if ((edit !== undefined && draft.edit === edit) || (draft.left && !isUnkept(field, draft))) putDraft(key, undefined);
    else if (isSame(field, text.is, draft.sent ?? draft.of)) {
      // The write that is on its way goes first, then what puts it back, and the next one after both.
      const { sent: _, write: __, ...rest } = draft;
      putDraft(key, { ...rest, of: text.was });
      if (draft.left) keep(store, act.id, field, true);
    }
  }
}
