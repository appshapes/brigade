// The questions and the decisions among some comments: which waits, what settles it, and how they read after an act here that the
// server has not answered. The board works out the rest: what an act that is not of this tab did comes read already.

import type { Comment, Decision, DecisionOption, DecisionRef, Person } from "../shapes.ts";
import { askedBy, isDecided, type Deciding } from "./acts.ts";
import { onProject } from "./named.ts";
import { requirementOf } from "./project.ts";
import type { Shown } from "./store.ts";

export type Decided = Comment & { decision: Decision };
export const isDecision = (one: Comment): one is Decided => !!one.decision;

/** Whether a question waits for an answer: it has none, or some that were given apart and are not alike. */
export const isOpen = ({ kind, reads }: Decision): boolean => kind === "question" && (reads === "open" || reads === "apart");

export const byVersion = (all: readonly Comment[], version: string | undefined): Decided | undefined =>
  version === undefined ? undefined : all.filter(isDecision).find(({ decision }) => decision.version === version);

/** What settles a question now, as far as it stands among the same comments. */
export const settling = ({ settled = [] }: Decision, all: readonly Comment[]): Decided[] => settled.flatMap(({ version }) => byVersion(all, version) ?? []);

export const chosenIn = ({ options = [] }: Decision): DecisionOption[] => options.filter(({ chosen }) => chosen);
/** What was decided, in the fewest words that say it. */
export const outcomeOf = (one: Decision): string => chosenIn(one).map(({ text }) => text).join("; ") || one.answer || "";

const isOption = (a: string, b: string): boolean => a.split(/\s+/).join(" ").toLowerCase() === b.split(/\s+/).join(" ").toLowerCase();

/** The options of an answer to those that were put: once one is chosen, the others are turned down. `answered` of the crate. */
export function answeredWith(put: DecisionOption[], said: DecisionOption[]): DecisionOption[] {
  const isChosen = said.some(({ chosen }) => chosen);
  const of = (text: string) => said.find((one) => isOption(one.text, text));
  const had = put.filter(({ text }) => isChosen || of(text)).map(({ text, recommended }): DecisionOption => {
    const { chosen, why } = of(text) ?? {};
    return { text, ...(recommended && { recommended }), ...(chosen && { chosen }), ...(why && { why }) };
  });
  return [...had, ...said.filter(({ text }) => !put.some((one) => isOption(one.text, text)))];
}

/** Who does an act, when, and what stands for the version of what it writes. */
export interface Writer {
  at: string;
  you: Pick<Person, "id" | "name"> | undefined;
  people: readonly Person[];
  /** What the decisions stand on, as the server names it. */
  place: string;
  version: string;
}

/** The comments with what an act on a decision writes among them. */
export function decidedOn(all: readonly Comment[], act: Deciding, { at, you, people, place, version }: Writer): Comment[] {
  const ref = (version: string): DecisionRef => ({ in: place, version });
  const by = you ? { by: you.name, by_id: you.id } : {};
  const with_ = (decision: Decision): Comment => ({ at, ...by, text: "", decision });
  const change = (read: (one: Decision) => Decision): Comment[] => all.map((one) => (one.decision ? { ...one, decision: read(one.decision) } : one));
  const said = (of: Extract<Deciding, { do: "add-decision" | "answer-decision" }>) => ({
    ...(of.answer && { answer: of.answer }), ...(of.given && { given: of.given }), ...(of.links?.length && { links: of.links }), ...(of.next && { next: of.next }),
    ...(you && { given_by: you.name, given_by_id: you.id }),
  });
  switch (act.do) {
    case "add-decision": {
      const { question, options, replaces } = act;
      const what = { version, question, ...(options?.length && { options }) };
      if (!isDecided(act)) return [...all, with_({ ...what, kind: "question", reads: "open", ...askedBy(act.of, { people: [...people] }), ...(act.by && { by: act.by }) })];
      return [...all, with_({ ...what, kind: "decision", reads: "stands", ...said(act), ...(replaces?.length && { replaces }) })];
    }
    case "answer-decision": {
      const options = answeredWith(byVersion(all, act.version)?.decision.options ?? [], act.options ?? []);
      const over = act.over ?? [];
      const read = (one: Decision): Decision => {
        if (one.version === act.version) return { ...one, reads: "answered", settled: [ref(version)] };
        if (!over.includes(one.version)) return one;
        const { apart: _, ...rest } = one;
        return { ...rest, reads: "settled" };
      };
      return [...change(read), with_({ version, kind: "answer", to: act.version, reads: "stands", ...(options.length > 0 && { options }), ...said(act) })];
    }
    case "withdraw-decision": {
      const read = (one: Decision): Decision => (one.version === act.version ? { ...one, reads: "withdrawn", settled: [ref(version)] } : one);
      return [...change(read), with_({ version, kind: "withdrawn", to: act.version, reads: "stands", why: act.why })];
    }
    case "take-back-decision": {
      // What it took the place of stands again. A decision names that. An answer does not, and only one before it is known to be the
      // one: with several the question asks until the server says, because a question more is better than one less.
      const back = all.filter(isDecision).find(({ decision }) => decision.settled?.length === 1 && decision.settled[0]!.version === act.version)?.decision;
      const named = byVersion(all, act.version)?.decision.replaces?.map(({ version }) => version);
      const before = back ? all.filter(isDecision).filter(({ decision }) => decision.to === back.version && (named ? named.includes(decision.version) : decision.reads === "settled")) : [];
      const last = before.length === 1 ? before[0]!.decision : undefined;
      const readsBy = (version: string | undefined): string => {
        const kind = byVersion(all, version)?.decision.kind;
        return kind === "withdrawn" || kind === "ended" ? kind : "answered";
      };
      const read = (one: Decision): Decision => {
        if (one.version === act.version) return { ...one, reads: "taken_back" };
        if (last && one.version === last.version) return { ...one, reads: "stands" };
        if (last && one.version === back!.version) return { ...one, settled: [ref(last.version)], reads: readsBy(last.version) };
        const without = (refs: DecisionRef[] = []) => refs.filter((had) => had.version !== act.version);
        if (one.settled?.some((had) => had.version === act.version)) {
          const { settled, ...rest } = one;
          const left = without(settled);
          return left.length > 0 ? { ...rest, settled: left, reads: left.length > 1 ? "apart" : readsBy(left[0]!.version) } : { ...rest, reads: "open" };
        }
        if (one.apart?.some((had) => had.version === act.version)) {
          const { apart, ...rest } = one;
          const left = without(apart);
          return left.length > 0 ? { ...rest, apart: left } : { ...rest, reads: "stands" };
        }
        if (one.replaced_by?.some((had) => had.version === act.version)) {
          const { replaced_by, ...rest } = one;
          const left = without(replaced_by);
          return left.length > 0 ? { ...rest, replaced_by: left } : { ...rest, reads: "stands" };
        }
        return one;
      };
      return [...change(read), with_({ version, kind: "taken_back", to: act.version, reads: "stands" })];
    }
  }
}

/** Whether a question there asks somebody: there is anybody else whom it reaches, and it is work on the lists, or something that is asked for still. */
export function canAsk(shown: Shown, id: string): boolean {
  if (!shown.people.some(({ id }) => id !== shown.you && !shown.gone.includes(id))) return false;
  const item = shown.byId.get(id);
  if (item) return item.stands === "lists";
  const { project, requirement } = onProject(id) ?? {};
  if (!shown.projects?.some((one) => one.id === project)) return false;
  return !requirement || !["dropped", "replaced"].includes(requirementOf(shown.pages, id)?.one.reads ?? "dropped");
}
