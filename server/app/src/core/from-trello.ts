// What is said while a board at Trello is waited for.

import type { FromTrelloAnswer, ToolTrouble } from "../shapes.ts";

const many = (count: number, of: string): string => `${count} ${of}${count === 1 ? "" : "s"}`;

/** How long ago something was, in the largest unit that has one. Another machine's clock may be a little ahead of this one's. */
export function ago(milliseconds: number): string {
  const seconds = Math.floor(milliseconds / 1000);
  if (seconds < 1) return "just now";
  if (seconds < 60) return `${many(seconds, "second")} ago`;
  if (seconds < 3600) return `${many(Math.floor(seconds / 60), "minute")} ago`;
  if (seconds < 86_400) return `${many(Math.floor(seconds / 3600), "hour")} ago`;
  return `${many(Math.floor(seconds / 86_400), "day")} ago`;
}

/** So long after it was begun, whoever waits is told what may be the reason. */
export const LONG = 5 * 60_000;

/** Why none is there yet: what is so, and what comes of it or can be done. */
export function noBoardYet({ word, is_strangers }: FromTrelloAnswer, seen_seconds: number | undefined, waited: number): [string, string] {
  const seen = seen_seconds === undefined ? "" : `, seen ${ago(seen_seconds * 1000)}`;
  if (is_strangers) return ["There is a list with this name, but we cannot tell that an admin of its board made it.", "Ask an admin of that board to make one with this name too. This page goes on looking."];
  if (waited >= LONG) {
    return [
      `${word ? "No such list" : "No new board"} for ${Math.floor(waited / 60_000)} minutes now${seen}.`,
      "Did Trello refuse the address? Some companies let only their own people onto their boards. Then ask an admin of your Trello workspace to let Brigade in. This page goes on looking.",
    ];
  }
  return word ? [`No such list yet${seen}.`, "Your board shows up here by itself. The name is good for one hour."] : [`No new board yet${seen}.`, "Yours shows up here by itself."];
}

/** What is wrong with the tool, or with the server's account there, and when it answered last: what is so, and what can be done. */
export function troubleSaid(trouble: ToolTrouble, seen_seconds: number | undefined, tool = "Trello"): [string, string] {
  if (trouble === "refused") return [`${tool} does not let Brigade in at the moment.`, "Whoever runs this server can see why. This page goes on looking."];
  const seen = seen_seconds === undefined ? "" : ` It last did ${ago(seen_seconds * 1000)}.`;
  return [trouble === "busy" ? `${tool} asks Brigade to wait a moment.` : `${tool} does not answer at the moment.${seen}`, "This page goes on looking."];
}
