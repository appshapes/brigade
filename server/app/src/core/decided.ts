// A question, its answer or a decision in words, until the page has a place of its own for them: they stand among the comments
// and have no text of their own.

import type { Comment, Decision } from "../shapes.ts";

const list = (options: Decision["options"], isQuestion: boolean): string =>
  (options ?? []).map(({ text, why, chosen, recommended }) => {
    const how = [chosen ? "chosen" : isQuestion ? "" : "turned down", recommended ? "recommended" : ""].filter(Boolean).join(", ");
    return `- ${text}${how && ` (${how})`}${why ? `: ${why}` : ""}`;
  }).join("\n");

/**
 * What a comment says, in Markdown. `all` are the comments it stands among: an answer names its question by those. `name` is how the
 * page calls somebody whose word it is.
 */
export function textOf({ text, decision: one }: Comment, all: readonly Comment[], name: (who: string, id: string | undefined) => string = (who) => who): string {
  if (!one) return text;
  const to = all.find(({ decision }) => decision && decision.version === one.to)?.decision;
  const about = one.question || to?.question || "";
  const by = one.by_session ? "a session" : one.given_by && name(one.given_by, one.given_by_id);
  const head = {
    question: one.of ? `Asked ${name(one.of, one.of_id)}` : "Asked",
    answer: by ? `Answered by ${by}` : "Answered",
    decision: by ? `Decided by ${by}` : "Decided",
    withdrawn: "Withdrew the question",
    ended: one.how === "default" ? "Nobody answered in time, and what was recommended was done" : "Closed the question without an answer",
    taken_back: "Took back what was decided",
  }[one.kind];
  const open = one.kind === "question" && one.by ? `An answer is needed by ${one.by}.` : "";
  const over = ({ replaced: "Something else was decided since.", taken_back: "This was taken back.", apart: one.kind === "question" ? "It has two answers that are not alike." : "Something else was decided apart from this, and it is not settled which holds." } as Record<string, string>)[one.reads ?? ""];
  const parts = [`**${head}${about ? ":" : "."}** ${about}`.trim(), list(one.options, one.kind === "question"), one.answer, one.why, open, over, ...(one.links ?? [])];
  return parts.filter(Boolean).join("\n\n");
}
