// The files of a stand-in server, in memory: enough of `store.rs` and of `brigade-board`'s rules for them for the app to be tested against.

import { createHash } from "node:crypto";
import type { BoardFile, FileAnswer, FileAsk, NewFile } from "../src/shapes.ts";
import { refuse, type Whole } from "./board.ts";

type Facts = NonNullable<FileAnswer["file"]>;
interface Kept {
  facts: Facts;
  bytes: Buffer;
  small?: Buffer;
}

/** What a file is, by its first bytes. */
function read(bytes: Buffer): Pick<Facts, "kind" | "wide" | "high"> {
  if (bytes.subarray(0, 4).toString("latin1") === "\x89PNG") return { kind: "image/png", wide: bytes.readUInt32BE(16), high: bytes.readUInt32BE(20) };
  if (bytes.readUInt16BE(0) === 0xffd8) {
    for (let at = 2; at + 9 < bytes.length; at += 2 + bytes.readUInt16BE(at + 2)) {
      const mark = bytes[at + 1]!;
      if (mark >= 0xc0 && mark <= 0xc3) return { kind: "image/jpeg", wide: bytes.readUInt16BE(at + 7), high: bytes.readUInt16BE(at + 5) };
    }
  }
  const text = bytes.toString("utf8");
  return bytes.length <= 512 << 10 && Buffer.from(text).equals(bytes) && !text.includes("\0") ? { kind: "text/plain" } : {};
}

export class Files {
  private coming = new Map<string, Buffer>();
  kept = new Map<string, Kept>();

  /** Puts one here as if somebody had sent it. */
  put(bytes: Buffer, upload: string = createHash("sha256").update(bytes).digest("hex")): Facts {
    const id = createHash("sha256").update(upload).digest("hex").slice(0, 16);
    const facts = { id, size: bytes.length, print: `sha256:${createHash("sha256").update(bytes).digest("hex")}`, ...(bytes.length > 2 ? read(bytes) : {}) };
    const small = this.coming.get(`${upload} small`);
    this.kept.set(id, { facts: { ...facts, ...(small && { small: true as const }) }, bytes, ...(small && { small }) });
    return this.kept.get(id)!.facts;
  }

  take({ upload, size, print, at, bytes, small }: FileAsk, most: number): FileAnswer {
    if (size > most) refuse("invalid_input", "too_large", `The file is larger than this server takes: at most ${most / 1_000_000} MB.`, "size");
    const key = `${upload}${small ? " small" : ""}`;
    const had = this.coming.get(key) ?? Buffer.alloc(0);
    if (at !== had.length) return { here: had.length };
    const all = Buffer.concat([had, Buffer.from(bytes, "base64")]);
    this.coming.set(key, all);
    if (all.length < size) return { here: all.length };
    if (`sha256:${createHash("sha256").update(all).digest("hex")}` !== print) refuse("conflict", "not_as_sent", "The file did not arrive as it was sent. Add it again.");
    return { here: size, file: small ? { id: "", size, print } : this.put(all, upload) };
  }

  /** What an act does with the files of a work item, and how its history says it. */
  change(whole: Whole, { add = [], remove = [], back = [] }: { add?: NewFile[] | undefined; remove?: string[] | undefined; back?: string[] | undefined }, by: Pick<BoardFile, "at" | "by" | "by_id" | "session">): { what: string[]; files: string[] } {
    if (add.length + remove.length + back.length > 20) refuse("invalid_argument", "too_many", "At most 20 files go on a work item at once.");
    const [what, files]: [string[], string[]] = [[], []];
    const here = () => (whole.files ??= []);
    const gone = () => (whole.files_gone ??= []);
    const did = (is: string, { id, name }: NewFile) => (what.push(`${is} ${name}`), files.push(id));
    for (const { id, name } of add) {
      const kept = this.kept.get(id) ?? refuse("not_found", "no_such_file", "The file is not on the server any more. Add it again.", "add");
      if (here().some((one) => one.id === id)) continue;
      here().push({ ...kept.facts, name, ...by });
      did("added", { id, name });
    }
    for (const id of remove) {
      const nth = here().findIndex((one) => one.id === id);
      if (nth < 0 && gone().some((one) => one.id === id)) continue;
      if (nth < 0) refuse("not_found", "no_such_file", "The work item does not have that file.", "remove");
      const [one] = here().splice(nth, 1);
      gone().unshift({ ...one!, gone_at: by.at });
      did("removed", one!);
    }
    for (const id of back) {
      const nth = gone().findIndex((one) => one.id === id);
      if (nth < 0) continue;
      const [{ gone_at: _, ...one }] = gone().splice(nth, 1) as [BoardFile];
      whole.files = [...here(), one].sort((a, b) => (a.at < b.at ? -1 : 1));
      did("put back", one);
    }
    if (here().length === 0) delete whole.files;
    if (gone().length === 0) delete whole.files_gone;
    return { what, files };
  }
}
