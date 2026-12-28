// The questions and the decisions of a board that lives in memory: `decisions.rs` and `act/deciding.rs` of the crate, but for what no
// test here comes to, which is that decisions name each other in a circle.

import { randomBytes } from "node:crypto";
import { answeredWith, isOpen, outcomeOf } from "../src/core/decisions.ts";
import type { Assignee, Comment, Decision, DecisionAct, DecisionLine, DecisionOption, DecisionRef, Item, AnsweredQuestion, OpenQuestion, Wait } from "../src/shapes.ts";
import { block, checked, LIMITS, now, oneLine, refuse, said, type Author } from "./board.ts";

type Reads = NonNullable<Decision["reads"]>;
type One = Comment & { decision: Decision };
/** What decisions stand on, and whether a question on it still asks anybody. */
interface Place {
  comments: Comment[];
  asks: () => boolean;
}
/** What the board makes of the words of an act. */
interface Around {
  who: (to: Assignee) => Pick<Item, "assignee" | "assignee_id">;
  next: (next: Wait[]) => Wait[];
}

const DAY = /^\d{4}-\d\d-\d\d$/;
/** `in_a_line` of the crate. */
const inALine = (text: string): string => {
  const flat = [...text.trim().split(/\s+/).join(" ")];
  return flat.length > 200 ? `${flat.slice(0, 200).join("").trimEnd()}…` : flat.join("");
};
const chose = ({ options = [] }: Decision): string[] => options.filter(({ chosen }) => chosen).map(({ text }) => oneLine(text).toLowerCase()).sort();

export class Decisions {
  private readonly places = new Map<string, Place>();
  /** The answers that the writer of each had read, by its version. */
  private readonly knew = new Map<string, string[]>();

  /** Says where some stand, for as long as the board is there. */
  at(place: string, on: Place): void {
    this.places.set(place, on);
    this.read();
  }

  /** What settles a question that a person put in the app, where that is somebody else's word: `replies` of the crate. */
  answered(isThere: (place: string) => boolean): AnsweredQuestion[] | undefined {
    if (this.places.size === 0) return undefined;
    const told = new Map<string, AnsweredQuestion>();
    for (const [place, { comments }] of this.places) for (const { decision: put, by_id: to, session } of isThere(place) ? comments : []) {
      if (put?.kind !== "question" || !to || session) continue;
      for (const { in: at_, version } of put.settled ?? []) {
        const { decision: one, at, by, by_id } = this.places.get(at_)!.comments.find(({ decision }) => decision?.version === version)!;
        const whose = one!.given_by || one!.given_by_id ? { by: one!.given_by ?? "", id: one!.given_by_id } : { by: by ?? "", id: by_id };
        if ((one!.kind !== "answer" && one!.kind !== "decision") || whose.id === to) continue;
        told.set(`${to} ${version}`, { in: at_, version, to, at, by: whose.by, ...(whose.id && { by_id: whose.id }), words: inALine(outcomeOf(one!)), ...(one!.by_session && { by_session: true }) });
      }
    }
    const had = new Map<string, number>();
    return [...told.values()].sort((a, b) => (a.at < b.at ? 1 : -1)).filter(({ to }) => had.set(to, (had.get(to) ?? 0) + 1).get(to)! <= 50);
  }

  /** The questions that wait, or nothing where nobody ever wrote one. */
  asked(): OpenQuestion[] | undefined {
    if (this.places.size === 0) return undefined;
    const open = [...this.places].filter(([, { asks }]) => asks()).flatMap(([place, { comments }]) =>
      comments.flatMap(({ at, by, by_id, session, decision: one }): OpenQuestion[] => (one && isOpen(one) ? [{
        in: place, version: one.version, question: one.question!, ...(one.of && { of: one.of }), ...(one.of_id && { of_id: one.of_id }), ...(one.by && { needed_by: one.by }),
        ...(one.reads === "apart" && { apart: true }), at, ...(by && { by }), ...(by_id && { by_id }), ...(session && { session }),
      }] : [])));
    return open.sort((a, b) => (a.at < b.at ? -1 : 1));
  }

  /** Whom the open questions there ask, and what the decisions there left waiting: `own` is what the item waits on besides. */
  waits(place: string, own: Wait[], settled: ReadonlySet<string>): Wait[] {
    const { comments, asks } = this.places.get(place)!;
    const all = comments.flatMap(({ decision }) => decision ?? []);
    const asked = all.filter((one) => asks() && isOpen(one) && one.of).map((one): Wait => ({ member: one.of!, ...(one.of_id && { member_id: one.of_id }), question: one.version, ...(one.reads === "apart" && { apart: true }) }));
    const out = [...own];
    const key = (wait: Wait) => JSON.stringify(["item" in wait ? wait.item : "release" in wait ? wait.release : [wait.member_id ?? wait.member, wait.for]]);
    for (const { version, next = [], reads } of all) {
      if (reads !== "stands" || settled.has(version)) continue;
      for (const wait of next) if (!out.some((had) => key(had) === key(wait))) out.push({ ...wait, decision: version });
    }
    return [...asked, ...out];
  }
  has = (place: string): boolean => this.places.has(place);

  /** One in a line: an answer has the words of its question, and a question what came of it. */
  line(place: string, version: string): DecisionLine | undefined {
    const find = (version: string | undefined) => this.places.get(place)?.comments.find(({ decision }) => decision && decision.version === version);
    const had = find(version);
    if (!had?.decision) return undefined;
    // What settles a question can stand elsewhere.
    const by = had.decision.settled?.at(-1);
    const last = by && this.places.get(by.in)?.comments.find(({ decision }) => decision && decision.version === by.version);
    const { kind, reads, of, of_id, to } = had.decision;
    const { at, decision: { options, answer, given_by, given_by_id, by_session, given, how } } = (last ?? had) as One;
    // What takes an answer back is of the answer, and that of the question.
    const of_it = find(to)?.decision;
    const question = had.decision.question ?? of_it?.question ?? find(of_it?.to)?.decision?.question;
    const chosen = options?.filter(({ chosen }) => chosen).map(({ text }) => inALine(text));
    const took = kind === "taken_back" ? of_it?.kind : undefined;
    return {
      in: place, version, kind, at, ...(question && { question: inALine(question) }), ...(of && { of }), ...(of_id && { of_id }), ...(chosen?.length && { chosen }), ...(answer && { answer: inALine(answer) }),
      ...(given_by && { given_by }), ...(given_by_id && { given_by_id }), ...(by_session && { by_session }), ...(given && { given }), ...(how && { how }), ...(took && { took }), ...(reads && { reads }),
    };
  }

  /** Writes what an act says, and hands back its version and the words of the history; nothing where it was so already. */
  act(act: DecisionAct, comments: Comment[], by: Author, { who, next }: Around): { version: string; what: string } | undefined {
    const find = (version: string) => comments.find((one): one is One => one.decision?.version === version)?.decision ?? refuse("not_found", "no_such_decision", "The board has no such decision. Look at it as it is now.", "version");
    const question = (version: string) => {
      const one = find(version);
      return one.kind === "question" ? one : refuse("invalid_input", "not_a_question", "That is a decision, and no question. Write another in its place.", "version");
    };
    const write = (decision: Omit<Decision, "version">, what: string, knew: string[] = []) => {
      const version = randomBytes(4).toString("hex");
      this.knew.set(version, knew);
      comments.push({ at: now(), ...said(by), text: "", decision: { version, ...decision } });
      return { version, what };
    };
    const options = (all: DecisionOption[] = []): DecisionOption[] => {
      if (all.length > LIMITS.options) refuse("invalid_input", "too_many_options", `A question has ${LIMITS.options} options at most.`, "options");
      const said = all.map(({ text, why, chosen, recommended }): DecisionOption => ({
        text: checked(text, LIMITS.option, "option", block), ...(why?.trim() && { why: checked(why, LIMITS.option, "why", block) }), ...(chosen && { chosen }), ...(recommended && { recommended }),
      }));
      if (new Set(said.map(({ text }) => oneLine(text).toLowerCase())).size < said.length) refuse("invalid_input", "duplicate", "One option is there twice.", "options");
      return said;
    };
    const decides = (act: Extract<DecisionAct, { do: "add-decision" | "answer-decision" }>, put: DecisionOption[]) => {
      if (!act.answer?.trim() && !act.options?.some(({ chosen }) => chosen)) refuse("invalid_input", "answer_needed", "Say what was decided: choose an option, write it, or both.", "answer");
      if (act.given && !DAY.test(act.given)) refuse("invalid_input", "day_form", "Say a day, as 2026-12-24.", "given");
      if (act.given && Date.parse(act.given) > Date.now() + 14 * 3_600_000) refuse("invalid_input", "day_ahead", "That day is still to come.", "given");
      const all = answeredWith(put, options(act.options)).slice(0, LIMITS.options);
      return {
        ...(all.length > 0 && { options: all }), ...(act.answer?.trim() && { answer: checked(act.answer, LIMITS.decision, "answer", block) }), ...(act.given && { given: act.given }),
        ...(act.links?.length && { links: act.links.map((link) => checked(link, LIMITS.link, "links", oneLine)) }), ...(act.next && { next: next(act.next) }),
        ...(by.person ? { given_by: by.person.name, given_by_id: by.person.id } : { by_session: true as const }),
      };
    };
    switch (act.do) {
      case "add-decision": {
        const text = checked(act.question, LIMITS.decision, "question", block);
        const isSaid = !!act.answer?.trim() || !!act.options?.some(({ chosen }) => chosen);
        const { assignee: of, assignee_id: of_id } = who(act.of ?? null);
        if (act.by && !DAY.test(act.by)) refuse("invalid_input", "day_form", "Say a day, as 2026-12-24.", "by");
        const says = isSaid ? { kind: "decision" as const, ...decides(act, []), ...(act.replaces?.length && { replaces: act.replaces }) }
          : { kind: "question" as const, ...(act.options?.length && { options: options(act.options) }), ...(of && { of }), ...(of_id && { of_id }), ...(act.by && { by: act.by }) };
        for (const { in: place, version } of act.replaces ?? []) {
          const had = this.places.get(place)?.comments.find(({ decision }) => decision?.version === version)?.decision ?? refuse("not_found", "no_such_decision", "The board has no such decision. Look at it as it is now.", "replaces");
          if (["replaced", "taken_back", "settled"].includes(had.reads ?? "") || had.settled?.length) refuse("conflict", "decision_gone", "Something took the place of that decision. Look at what stands now.", "replaces");
        }
        const isAsked = ({ decision: one }: Comment) => one?.kind === "question" && one.reads === "open" && oneLine(one.question!).toLowerCase() === oneLine(text).toLowerCase() && !act.replaces?.some(({ version }) => version === one.version);
        if (comments.some(isAsked)) refuse("conflict", "asked_already", "That question is open here already. Answer it there.", "question");
        return write({ ...says, question: text }, isSaid ? "wrote down a decision" : "asked for a decision");
      }
      case "answer-decision": {
        const { version, settled = [], options } = question(act.version);
        const over = act.over ?? [];
        if (settled.some((had) => !over.includes(had.version))) refuse("conflict", "answered_already", "Somebody answered this while you wrote. Read their answer, and then say whether yours takes its place.", "version");
        const isMade = ({ in: place, version }: DecisionRef) => this.places.get(place)?.comments.some(({ decision }) => decision?.version === version && decision.kind === "decision");
        if (settled.some(isMade)) refuse("conflict", "decision_gone", "Something took the place of that decision. Look at what stands now.", "over");
        if (over.some((one) => !settled.some((had) => had.version === one))) refuse("conflict", "version", "Those answers are not the ones that stand. Look at them as they are now.", "over");
        return write({ kind: "answer", to: version, ...decides(act, options ?? []) }, "answered a question", over);
      }
      case "withdraw-decision": {
        const { version, reads, settled = [] } = question(act.version);
        if (reads === "withdrawn") return undefined;
        if (settled.length > 0) refuse("conflict", "answered_already", "Somebody answered this while you wrote. Read their answer, and then say whether yours takes its place.", "version");
        return write({ kind: "withdrawn", to: version, why: checked(act.why, LIMITS.option, "why", block) }, "withdrew a question");
      }
      case "take-back-decision": {
        const { version, kind, reads } = find(act.version);
        if (kind === "question") refuse("invalid_input", "is_a_question", "A question is withdrawn, with a word of why.", "version");
        if (kind === "taken_back") refuse("not_found", "no_such_decision", "The board has no such decision. Look at it as it is now.", "version");
        return reads === "taken_back" ? undefined : write({ kind: "taken_back", to: version }, "took back a decision");
      }
    }
  }

  /** Works out what each reads as: `read_all` of the crate. */
  read(): void {
    interface Node extends DecisionRef {
      one: Decision;
      at: string;
      by: string | undefined;
      over: Node[];
      under: Node[];
    }
    const all = [...this.places].flatMap(([place, { comments }]) => comments.flatMap(({ at, by_id, decision: one }): Node[] => (one ? [{ in: place, version: one.version, one, at, by: by_id, over: [], under: [] }] : [])));
    all.sort((a, b) => (a.at < b.at ? -1 : a.at > b.at ? 1 : a.version < b.version ? -1 : 1));
    const find = (place: string, version: string | undefined) => all.find((node) => node.in === place && node.version === version);
    for (const { one } of all) {
      delete one.settled;
      delete one.replaced_by;
      delete one.apart;
      delete one.reads;
    }
    for (const { in: place, one } of all.filter(({ one }) => one.kind === "taken_back")) {
      const of = find(place, one.to);
      if (!of || of.one.kind === "question" || of.one.kind === "taken_back") continue;
      of.one.reads = "taken_back";
      one.reads = "stands";
    }
    const counts = all.filter(({ one }) => one.kind !== "taken_back" && one.reads !== "taken_back");
    for (const node of counts) {
      const named = [find(node.in, node.one.to), ...(this.knew.get(node.version) ?? []).map((version) => find(node.in, version)), ...(node.one.replaces ?? []).map((had) => find(had.in, had.version))];
      for (const of of new Set(named)) if (of && of !== node && counts.includes(of)) (node.over.push(of), of.under.push(node));
    }
    const ref = ({ in: place, version }: Node): DecisionRef => ({ in: place, version });
    for (const { one, under } of counts.filter(({ one }) => one.kind !== "question")) {
      const by = under.filter(({ one }) => one.kind === "decision");
      if (by.length > 0) one.replaced_by = by.map(ref);
      one.reads = by.length > 0 ? "replaced" : under.length > 0 ? "settled" : "stands";
    }
    const standing = ({ under }: Node): Node[] => [...new Set(under.flatMap((node) => [node, ...standing(node)]))].filter(({ one }) => one.kind !== "question" && one.reads !== "settled" && one.reads !== "replaced").sort((a, b) => counts.indexOf(a) - counts.indexOf(b));
    const giver = ({ one, by }: Node) => (one.by_session ? `session ${by}` : (one.given_by_id ?? one.given_by));
    const isLike = (a: Node, b: Node) => (chose(a.one).length + chose(b.one).length === 0 ? giver(a) === giver(b) : chose(a.one).join("\n") === chose(b.one).join("\n"));
    for (const node of counts) {
      const settle = standing(node);
      if (settle.length === 0 && node.one.kind !== "question") continue;
      const answers = settle.filter(({ one }) => one.kind !== "withdrawn" && one.kind !== "ended");
      const reads: Reads = settle.length === 0 ? "open" : answers.length === 0 ? settle.at(-1)!.one.kind : answers.length === settle.length && answers.every((one) => isLike(one, answers[0]!)) ? "answered" : "apart";
      if (node.one.kind === "question") {
        node.one.reads = reads;
        if (settle.length > 0) node.one.settled = settle.map(ref);
      }
      if (reads === "apart") for (const of of settle) Object.assign(of.one, { reads: "apart", apart: settle.filter((other) => other !== of).map(ref) });
    }
  }
}
