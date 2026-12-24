// One request to the server.

import type { Envelope, Refusal, Requests } from "../shapes.ts";

/** A request that was not done: the server's refusal, or no answer at all. */
export class Failed extends Error {
  code: string;
  reason: string | undefined;
  field: string | undefined;
  /** Whether the same request can succeed later. */
  retryable: boolean;
  /** How long to wait before that, when the server said so. */
  wait: number | undefined;

  constructor({ code, message, retryable, retry_after_ms, details }: Refusal) {
    super(message);
    this.code = code;
    this.reason = details?.reason;
    this.field = details?.field;
    this.retryable = retryable;
    this.wait = retry_after_ms;
  }
}

const unreached: Refusal = { code: "unavailable", message: "The server could not be reached.", retryable: true };

export async function ask<Name extends keyof Requests>(
  name: Name,
  body: Requests[Name]["asks"],
  signal?: AbortSignal,
): Promise<Requests[Name]["answers"]> {
  let answer: Envelope<Requests[Name]["answers"]>;
  try {
    const response = await fetch(`/app/api/${name}`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "Brigade-App": "1" },
      body: JSON.stringify(body),
      ...(signal ? { signal } : {}),
    });
    answer = (await response.json()) as typeof answer;
  } catch {
    throw new Failed(unreached);
  }
  if (!answer.ok) throw new Failed(answer.error);
  return answer.result;
}

/** The person is not let in here any more. Anything else that goes wrong may be better in a moment. */
export const isOut = (error: unknown): boolean =>
  error instanceof Failed && (error.code === "unauthenticated" || error.code === "unauthorized");

/** What went wrong as a sentence for a person. */
export function sentence(error: unknown): string {
  const said = error instanceof Error ? error.message : String(error);
  const text = said.charAt(0).toUpperCase() + said.slice(1);
  return /[.!?]$/.test(text) ? text : `${text}.`;
}
