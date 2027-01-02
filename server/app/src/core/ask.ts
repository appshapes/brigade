// One request to the server.

import type { DoorRequests, Envelope, MeAnswer, Refusal, Requests } from "../shapes.ts";
import { isGone, isHere, isRefused, isSettled, leaves, ON_ITS_WAY } from "./leaving.ts";

/** A request that was not done: the server's refusal, or no answer at all. */
export class Failed extends Error {
  code: string;
  reason: string | undefined;
  field: string | undefined;
  /** Whether the same request can succeed later. */
  retryable: boolean;
  /** By which the server's log says what broke. */
  reference: string | undefined;
  /** How long to wait before that, when the server said so. */
  wait: number | undefined;

  constructor({ code, message, retryable, retry_after_ms, details }: Refusal) {
    super(message);
    this.code = code;
    this.reason = details?.reason;
    this.field = details?.field;
    this.reference = details?.reference;
    this.retryable = retryable;
    this.wait = retry_after_ms;
  }
}

/** How long a board has to come, on a slow line too. Nobody looks at an empty page for longer. */
export const LOADS = 60_000;

const unreached: Refusal = { code: "unavailable", message: "The server could not be reached.", retryable: true };

/**
 * Waits for a task of its own. WebKit may run what waits for an answer between two listeners of one key press, and React
 * then draws the field as it was before the key: the letter is gone.
 */
const ownTask = (): Promise<void> =>
  new Promise((then) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      port1.close();
      then();
    };
    port2.postMessage(0);
  });

/**
 * Whose page this is, once `me` has said it. The cookie is the whole browser's: when somebody else signs in in another tab, the
 * server refuses what this page asks, so that nothing of the one is done as the other.
 */
let account: string | undefined;
export const isOf = (id: string | undefined): void => void (account = id);

/** Hears of a request that the server refused because nobody, or somebody else, is signed in here now. */
const refusals = new Set<() => void>();
export const onSignedOut = (heard: () => void): (() => void) => {
  refusals.add(heard);
  return () => void refusals.delete(heard);
};

/** The most of a body that a browser still delivers once the page is gone is 64 KiB. */
const OUTLIVES = 60_000;
/** Whether a request outlives the page it was made on: the browser sees to it that it arrives. */
export const outlives = (body: unknown): boolean => new TextEncoder().encode(JSON.stringify(body)).length <= OUTLIVES;

type All = Requests & DoorRequests;

/** `keepalive` has a request outlive the page, when it is short enough for that. */
export async function ask<Name extends keyof All>(
  name: Name,
  body: All[Name]["asks"],
  signal?: AbortSignal,
  keepalive = false,
): Promise<All[Name]["answers"]> {
  let answer: Envelope<All[Name]["answers"]>;
  const [asked, by] = [Date.now(), account];
  try {
    const response = await fetch(`/app/api/${name}`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "Brigade-App": "1", ...(account !== undefined && name !== "me" && { "Brigade-Account": account }) },
      body: JSON.stringify(body),
      // The page's address can hold what somebody searched for.
      referrerPolicy: "origin",
      ...(signal ? { signal } : {}),
      ...(keepalive ? { keepalive } : {}),
    });
    answer = (await response.json()) as typeof answer;
  } catch {
    throw new Failed(unreached);
  } finally {
    await ownTask();
  }
  if (!answer.ok) {
    if (answer.error.code === "unauthenticated") {
      if (name === "me") isHere(undefined, asked);
      else {
        if (by !== undefined) isRefused(by);
        for (const heard of refusals) heard();
      }
    }
    throw new Failed(answer.error);
  }
  if (name === "me") isHere((answer.result as MeAnswer).account.id, asked);
  // These two a page asks for as long as it is open. Some others are answered whoever is signed in.
  else if (by !== undefined && (name === "board" || name === "changes")) isHere(by, asked);
  return answer.result;
}

/**
 * Signs this page's person out, and lets go of what they wrote here and did not send, in every tab. It comes back once they are signed
 * out, also when the answer that says so was lost. It throws when they are not, and when nobody knows. Whoever was signed out here before
 * is refused: their texts go, and elsewhere nothing was done.
 */
export async function signsOut(everywhere: boolean): Promise<void> {
  const id = account;
  if (id !== undefined) leaves(id);
  try {
    // Whoever closes the tab right after the press is signed out all the same.
    await ask("sign-out", { everywhere }, AbortSignal.timeout(ON_ITS_WAY), true);
  } catch (error) {
    const isNobody = (error: unknown) => error instanceof Failed && error.code === "unauthenticated";
    const isRefusal = isNobody(error);
    const isOver = isRefusal || (await ask("me", {}, AbortSignal.timeout(20_000)).then(() => (id !== undefined && isSettled(id), false), isNobody));
    if (isOver && id !== undefined) isGone(id);
    // They may have been signed out here before they pressed, and then nothing was done elsewhere.
    if (isOver && !isRefusal && everywhere) throw new Error("You are signed out here. Nobody knows whether you are everywhere else: sign in, and press it once more.");
    if (isRefusal || !isOver) throw error;
  }
  if (id !== undefined) isGone(id);
}

/**
 * For what is asked again and again: each asking gets a function that takes its answer, and says whether that is to be believed.
 * One that is older than another that was taken is not: it says what was so before.
 */
export function inTurn(): () => () => boolean {
  let asked = 0;
  let taken = 0;
  return () => {
    const nth = ++asked;
    return () => nth >= taken && ((taken = nth), true);
  };
}

/** The person is not let in here any more. Anything else that goes wrong may be better in a moment. */
export const isOut = (error: unknown): boolean => {
  const code = error instanceof Failed ? error.code : error;
  return code === "unauthenticated" || code === "unauthorized";
};
/** They are signed in, and are not let in to this team. */
export const isNotLetIn = (error: unknown): error is Failed => error instanceof Failed && error.code === "unauthorized";

/** What went wrong as a sentence for a person. */
export function sentence(error: unknown): string {
  const said = error instanceof Error ? error.message : String(error);
  const text = said.charAt(0).toUpperCase() + said.slice(1);
  return /[.!?]$/.test(text) ? text : `${text}.`;
}
