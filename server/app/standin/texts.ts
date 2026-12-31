// Every version that a text of the stand-in's board has had, and which of them stand: `Versions` of the crate, and no more than the app asks of it.

import { randomBytes } from "node:crypto";
import type { HadText, Texts, TextsAnswer, TextVersion, Theirs, Writer } from "../src/shapes.ts";

type By = { at: string; by?: string; by_id?: string; session?: string; theirs?: Theirs };
/** Who wrote something, of what says more. */
export const written = (of: By | undefined): Writer | undefined => of && { at: of.at, ...(of.by && { by: of.by }), ...(of.by_id && { by_id: of.by_id }), ...(of.session && { session: of.session }), ...(of.theirs && { theirs: of.theirs }) };
interface One {
  /** In the order in which they came to be shown. */
  all: HadText[];
  /** What nobody has written over, the shown one first. */
  stands: TextVersion[];
  /** Which of all a version is, whatever name it had when somebody chose it. */
  of: Map<string, HadText>;
}

export class Versions {
  private all = new Map<string, One>();

  /** `place` and `field` as `texts` asks for them, `was` the text before anything was written here, and `first` who wrote that. */
  private of(place: string, field: string, was: string, first: By): One {
    const key = `${place} ${field}`;
    if (!this.all.has(key)) {
      const made = { version: randomBytes(4).toString("hex"), text: was, ...first };
      this.all.set(key, was ? { all: [made], stands: [made], of: new Map([[made.version, made]]) } : { all: [], stands: [], of: new Map() });
    }
    return this.all.get(key)!;
  }

  /** Whether another version stands there than those that somebody had read. */
  isUnread = (place: string, field: string, read: string[]): boolean => !!this.all.get(`${place} ${field}`)?.stands.some(({ version }) => !read.includes(version));

  /** Writes one over the one shown, over all there are, or, for what two wrote at the same time, over none. Hands back what the history says. */
  write(place: string, field: string, text: string, by: By, { was, first, over }: { was: string; first: By; over: "shown" | "all" | "none" }): "changed" | "settled" | "changed and settled" | undefined {
    const one = this.of(place, field, was, first);
    const several = one.stands.length > 1;
    const isAnother = one.stands[0]?.text !== text;
    const isSettled = several && over === "all";
    if (!isAnother && !isSettled) return undefined;
    // What its writer had: the one shown, or, of two at the same time, what that one was written over.
    const shown = one.stands[0] && one.of.get(one.stands[0].version);
    const had = over === "none" ? shown && (shown.over ?? "") : shown?.version;
    const same = isSettled && one.stands.find((other) => other.text === text);
    if (isSettled) for (const other of one.stands) if (other !== same) one.of.get(other.version)!.not_kept = true;
    const made: TextVersion = { version: randomBytes(4).toString("hex"), text, ...by };
    const is: HadText = same ? one.of.get(same.version)! : { ...made, ...(had !== undefined && { over: had }) };
    if (same) (is.kept = written(by)!), one.all.splice(one.all.indexOf(is), 1);
    if (same || isAnother) one.all.push(is);
    one.of.set(made.version, is);
    one.stands = [made, ...(over === "all" ? [] : one.stands.slice(over === "shown" ? 1 : 0))];
    return isAnother ? (isSettled ? "changed and settled" : "changed") : "settled";
  }

  /** What stands of a text now: its name, and what is beside it. */
  shown(place: string, field: string): { version?: string; beside?: TextVersion[] } {
    const [shown, ...beside] = this.all.get(`${place} ${field}`)?.stands ?? [];
    return { ...(shown && { version: shown.version }), ...(beside.length > 0 && { beside }) };
  }

  told(place: string, fields: string[]): Texts {
    const all = fields.flatMap((field) => {
      const one = this.all.get(`${place} ${field}`);
      return one ? [[field, one] as const] : [];
    });
    const [open, had] = [all.filter(([, { stands }]) => stands.length > 1), all.filter(([, { all }]) => all.length > 1)];
    return {
      ...(open.length > 0 && { written: Object.fromEntries(open.map(([field, { stands }]) => [field, written(stands[0]!)!])) }),
      ...(had.length > 0 && { had: Object.fromEntries(had.map(([field, { all }]) => [field, all.length])) }),
    };
  }

  /** How many one answer has, which a test makes fewer. */
  most = 40;

  texts(place: string, field: string, before?: string): Omit<TextsAnswer, "position"> {
    const one = this.all.get(`${place} ${field}`);
    const beside = one?.stands.slice(1).map(({ version }) => one.of.get(version));
    const all = (one?.all ?? []).map((had) => ({ ...had, ...(beside!.includes(had) && { is_beside: true as const }) }));
    const those = before === undefined ? all : all.slice(0, all.findIndex(({ version }) => version === before));
    const texts = those.toReversed().slice(0, this.most);
    return { texts: structuredClone(texts), more: those.length - texts.length };
  }
}
