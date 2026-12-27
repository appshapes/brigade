// A decision in one line, on a page that has the whole of it elsewhere.

import type { DecisionLine } from "../shapes.ts";
import { dayOf, listed } from "./project.ts";

/** What came of a question in a few words, on one line: what was chosen, or else the answer. */
export const outcomeOf = ({ chosen, answer }: DecisionLine): string => (chosen?.length ? listed(chosen) : (answer ?? "")).replace(/\s+/g, " ").trim();

const SINCE: Partial<Record<string, string>> = { replaced: "Replaced since; decided", settled: "Answered again since; decided", taken_back: "Taken back; decided" };

/** Whose word it is and of which day, or what it waits for. `name` is how the page calls somebody, by the name and the id. */
export function lineWords(line: DecisionLine, name: (who: string, id: string | undefined) => string): string {
  const { kind, reads, of, of_id, given_by, given_by_id, by_session, given, at } = line;
  if (reads === "withdrawn") return "The question was withdrawn";
  if (reads === "ended") return isDoneAnyway(line) ? `Nobody answered; what was recommended was done on ${dayOf(at)}` : "Closed without an answer";
  if (kind === "question" && reads === "apart") return "Settled in ways that are not alike: it is asked again";
  if (kind === "question" && reads === "open") return of ? `Asked of ${name(of, of_id)}` : "Waits for an answer";
  const who = by_session ? "a session" : given_by ? name(given_by, given_by_id) : "somebody";
  const since = SINCE[reads ?? ""] ?? "Decided";
  return `${since} by ${who} on ${dayOf(given ?? at)}${reads === "apart" ? ", and something else apart from it" : ""}`;
}

/** Whether nobody answered, and what was to be done then was done. */
const isDoneAnyway = ({ how }: DecisionLine): boolean => how === "default";

/** Whether a question has come to nothing, or to nothing yet: what was said with that is a reason, and no outcome. */
export const isBare = (line: DecisionLine): boolean =>
  line.reads === "withdrawn" || (line.reads === "ended" && !isDoneAnyway(line)) || (line.kind === "question" && (line.reads === "open" || line.reads === "apart"));

/** Whether it counts no longer, or never came to anything. */
export const isOver = (line: DecisionLine): boolean => ["replaced", "settled", "taken_back", "withdrawn"].includes(line.reads ?? "") || (line.reads === "ended" && !isDoneAnyway(line));
