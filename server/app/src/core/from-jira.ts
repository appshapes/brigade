// What is said while a space of Jira is waited for.

import { ago, LONG } from "./from-trello.ts";

/** Whether what somebody typed has the form of a key, as the server takes it (`way.rs`): that of a work item has it in front of the number. */
export const isKey = (typed: string): boolean => /^[a-z][a-z0-9_]{1,254}(-|$)/i.test(typed.trim());

/**
 * Why the space is not there yet: what is so, and what comes of it or can be done. Which of the reasons it is stays unsaid, or somebody could type keys
 * and learn which spaces a company has. `isBack`: of a space that is here, called `of` by its name, and nobody typed a key.
 */
export function noCodeYet(of: string, seen_seconds: number | undefined, waited: number, isBack = false): [string, string] {
  const seen = seen_seconds === undefined ? "" : `, seen ${ago(seen_seconds * 1000)}`;
  if (waited < LONG) return [`No code in ${of} yet${seen}.`, "The space shows up here by itself, mostly within a minute. The code is good for one hour."];
  return [
    `No code in ${of} for ${Math.floor(waited / 60_000)} minutes now${seen}.`,
    `We see only that, and not why. ${isBack ? "Is" : "Is the key right, is"} Brigade in the space, and is the change saved in Jira? If nobody can change the name or the description, ask whoever runs your Jira: that can happen after a paid plan went back to Free. This page goes on looking.`,
  ];
}
