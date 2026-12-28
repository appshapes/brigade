// Every version that a text of the stand-in's board has had, and which of them stand: `Versions` of the crate, and no more than the app asks of it.

import { randomBytes } from "node:crypto";
import type { HadText, Texts, TextsAnswer, TextVersion, Writer } from "../src/shapes.ts";

type By = { at: string; by?: string; by_id?: string; session?: string };
interface One {
  /** The oldest first. */
  all: HadText[];
  /** What nobody has written over, the shown one first. */
  stands: TextVersion[];
}

export class Versions {
  private all = new Map<string, One>();

  /** `place` and `field` as `texts` asks for them, `was` the text before anything was written here, and `first` who wrote that. */
  private of(place: string, field: string, was: string, first: By): One {
    const key = `${place} ${field}`;
    if (!this.all.has(key)) {
      const made = { version: randomBytes(4).toString("hex"), text: was, ...first };
      this.all.set(key, was ? { all: [made], stands: [made] } : { all: [], stands: [] });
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
    if (!isAnother && !(several && over === "all")) return undefined;
    if (over === "all") for (const had of one.stands) if (several && had.text !== text) one.all.find(({ version }) => version === had.version)!.not_kept = true;
    const made = { version: randomBytes(4).toString("hex"), text, ...by };
    one.stands = [made, ...(over === "all" ? [] : one.stands.slice(over === "shown" ? 1 : 0))];
    if (isAnother) one.all.push({ ...made });
    const settled = several && over === "all";
    return isAnother ? (settled ? "changed and settled" : "changed") : "settled";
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
    const writer = ({ at, by, by_id, session }: TextVersion): Writer => ({ at, ...(by && { by }), ...(by_id && { by_id }), ...(session && { session }) });
    const [written, had] = [all.filter(([, { stands }]) => stands.length > 1), all.filter(([, { all }]) => all.length > 1)];
    return {
      ...(written.length > 0 && { written: Object.fromEntries(written.map(([field, { stands }]) => [field, writer(stands[0]!)])) }),
      ...(had.length > 0 && { had: Object.fromEntries(had.map(([field, { all }]) => [field, all.length])) }),
    };
  }

  /** How many one answer has, which a test makes fewer. */
  most = 40;

  texts(place: string, field: string, before?: string): Omit<TextsAnswer, "position"> {
    const all = this.all.get(`${place} ${field}`)?.all ?? [];
    const those = before === undefined ? all : all.slice(0, all.findIndex(({ version }) => version === before));
    const texts = those.toReversed().slice(0, this.most);
    return { texts: structuredClone(texts), more: those.length - texts.length };
  }
}
